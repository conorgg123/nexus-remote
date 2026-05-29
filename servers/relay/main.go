// Nexus Remote - Relay Server
//
// Provides a real TURN relay for WebRTC ICE fallback plus the HTTP endpoints
// used by the host and mobile clients to mint ephemeral ICE credentials.

package main

import (
	"crypto/hmac"
	"crypto/sha1"
	"encoding/base64"
	"encoding/json"
	"fmt"
	"log"
	"net"
	"net/http"
	"os"
	"strconv"
	"strings"
	"sync/atomic"
	"time"

	"github.com/gorilla/mux"
	"github.com/pion/logging"
	"github.com/pion/turn/v4"
)

const (
	turnRealm       = "nexus"
	turnPort        = 3478
	tokenTTLSeconds = 600
	devTURNSecret   = "dev-secret-change-me"
	defaultHTTPPort = 18081
	defaultPublicIP = "127.0.0.1"
)

// Config holds relay server configuration.
type Config struct {
	Port       int
	PublicIP   string
	TURNSecret string
}

// RelayServer is the HTTP facade for the embedded TURN server.
type RelayServer struct {
	config            Config
	turnServer        *turn.Server
	activeAllocations atomic.Int64
	totalAllocations  atomic.Int64
}

// NewRelayServer creates a new relay server.
func NewRelayServer(config Config) *RelayServer {
	return &RelayServer{config: config}
}

func longTermCredential(username, secret string) string {
	mac := hmac.New(sha1.New, []byte(secret))
	_, _ = mac.Write([]byte(username))
	return base64.StdEncoding.EncodeToString(mac.Sum(nil))
}

func authKey(username, realm, secret string) ([]byte, bool) {
	expiry, _, ok := strings.Cut(username, ":")
	if !ok {
		return nil, false
	}

	expiresAt, err := strconv.ParseInt(expiry, 10, 64)
	if err != nil || expiresAt < time.Now().Unix() {
		return nil, false
	}

	credential := longTermCredential(username, secret)
	return turn.GenerateAuthKey(username, realm, credential), true
}

func safeDeviceID(deviceID string) string {
	if deviceID == "" {
		return "unknown"
	}
	if len(deviceID) <= 8 {
		return deviceID
	}
	return deviceID[:8]
}

// StartTURN starts UDP and TCP TURN listeners on :3478.
func (s *RelayServer) StartTURN() error {
	publicIP := net.ParseIP(s.config.PublicIP)
	if publicIP == nil {
		return fmt.Errorf("invalid NEXUS_PUBLIC_IP %q", s.config.PublicIP)
	}

	udpListener, err := net.ListenPacket("udp4", fmt.Sprintf("0.0.0.0:%d", turnPort))
	if err != nil {
		return fmt.Errorf("listen TURN UDP: %w", err)
	}

	tcpListener, err := net.Listen("tcp4", fmt.Sprintf("0.0.0.0:%d", turnPort))
	if err != nil {
		_ = udpListener.Close()
		return fmt.Errorf("listen TURN TCP: %w", err)
	}

	generator := &turn.RelayAddressGeneratorStatic{
		RelayAddress: publicIP,
		Address:      "0.0.0.0",
	}

	turnServer, err := turn.NewServer(turn.ServerConfig{
		Realm:         turnRealm,
		LoggerFactory: logging.NewDefaultLoggerFactory(),
		AuthHandler: func(username, realm string, srcAddr net.Addr) ([]byte, bool) {
			key, ok := authKey(username, realm, s.config.TURNSecret)
			if !ok {
				log.Printf("TURN auth rejected: user=%s realm=%s src=%s", username, realm, srcAddr)
			}
			return key, ok
		},
		PacketConnConfigs: []turn.PacketConnConfig{{
			PacketConn:            udpListener,
			RelayAddressGenerator: generator,
		}},
		ListenerConfigs: []turn.ListenerConfig{{
			Listener:              tcpListener,
			RelayAddressGenerator: generator,
		}},
		EventHandler: turn.EventHandler{
			OnAllocationCreated: func(srcAddr, dstAddr net.Addr, protocol, username, realm string, relayAddr net.Addr, requestedPort int) {
				s.activeAllocations.Add(1)
				s.totalAllocations.Add(1)
				log.Printf("Allocation created: protocol=%s user=%s relay=%s src=%s", protocol, username, relayAddr, srcAddr)
			},
			OnAllocationDeleted: func(srcAddr, dstAddr net.Addr, protocol, username, realm string) {
				s.activeAllocations.Add(-1)
				log.Printf("Allocation deleted: protocol=%s user=%s src=%s", protocol, username, srcAddr)
			},
			OnAuth: func(srcAddr, dstAddr net.Addr, protocol, username, realm string, method string, verdict bool) {
				if !verdict {
					log.Printf("TURN auth failed: protocol=%s method=%s user=%s src=%s", protocol, method, username, srcAddr)
				}
			},
		},
	})
	if err != nil {
		_ = udpListener.Close()
		_ = tcpListener.Close()
		return fmt.Errorf("start TURN server: %w", err)
	}

	s.turnServer = turnServer
	log.Printf("TURN server listening on UDP/TCP :%d, realm=%s, public_ip=%s", turnPort, turnRealm, s.config.PublicIP)
	return nil
}

// RequestRelayToken returns standards-compatible ICE server credentials.
func (s *RelayServer) RequestRelayToken(w http.ResponseWriter, r *http.Request) {
	var req struct {
		DeviceID  string `json:"device_id"`
		PublicKey string `json:"public_key"`
	}

	if err := json.NewDecoder(r.Body).Decode(&req); err != nil {
		http.Error(w, "Invalid request", http.StatusBadRequest)
		return
	}

	deviceID := req.DeviceID
	if deviceID == "" {
		deviceID = "anonymous"
	}

	username := fmt.Sprintf("%d:%s", time.Now().Add(tokenTTLSeconds*time.Second).Unix(), deviceID)
	credential := longTermCredential(username, s.config.TURNSecret)

	log.Printf("TURN credentials issued for device: %s", safeDeviceID(req.DeviceID))

	w.Header().Set("Content-Type", "application/json")
	_ = json.NewEncoder(w).Encode(map[string]interface{}{
		"urls":       []string{fmt.Sprintf("turn:%s:%d?transport=udp", s.config.PublicIP, turnPort)},
		"username":   username,
		"credential": credential,
		"ttl":        tokenTTLSeconds,
	})
}

// Status returns relay server status.
func (s *RelayServer) Status(w http.ResponseWriter, r *http.Request) {
	w.Header().Set("Content-Type", "application/json")
	_ = json.NewEncoder(w).Encode(map[string]interface{}{
		"status":             "active",
		"turn_realm":         turnRealm,
		"turn_public_ip":     s.config.PublicIP,
		"turn_port":          turnPort,
		"active_allocations": s.activeAllocations.Load(),
		"total_allocations":  s.totalAllocations.Load(),
		"uptime":             time.Since(startTime).String(),
	})
}

var startTime = time.Now()

func main() {
	config := Config{
		Port:       defaultHTTPPort,
		PublicIP:   os.Getenv("NEXUS_PUBLIC_IP"),
		TURNSecret: os.Getenv("NEXUS_TURN_SECRET"),
	}

	if port := os.Getenv("PORT"); port != "" {
		if parsed, err := strconv.Atoi(port); err == nil {
			config.Port = parsed
		} else {
			log.Fatalf("Invalid PORT %q: %v", port, err)
		}
	}

	if config.PublicIP == "" {
		config.PublicIP = defaultPublicIP
		log.Printf("WARNING: NEXUS_PUBLIC_IP not set; using %s for local development", config.PublicIP)
	}

	if config.TURNSecret == "" {
		config.TURNSecret = devTURNSecret
		log.Printf("WARNING: NEXUS_TURN_SECRET not set; using dev fallback secret")
	}

	server := NewRelayServer(config)
	if err := server.StartTURN(); err != nil {
		log.Fatalf("TURN startup failed: %v", err)
	}
	defer func() {
		if server.turnServer != nil {
			_ = server.turnServer.Close()
		}
	}()

	router := mux.NewRouter()

	api := router.PathPrefix("/api/v1").Subrouter()
	api.HandleFunc("/relay/token", server.RequestRelayToken).Methods("POST")
	api.HandleFunc("/relay/status", server.Status).Methods("GET")

	router.HandleFunc("/health", func(w http.ResponseWriter, r *http.Request) {
		w.WriteHeader(http.StatusOK)
	})

	addr := fmt.Sprintf(":%d", config.Port)
	log.Printf("Relay HTTP server starting on %s", addr)

	if err := http.ListenAndServe(addr, router); err != nil {
		log.Fatalf("Server failed: %v", err)
	}
}
