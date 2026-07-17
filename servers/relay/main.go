// Nexus Remote - Relay Server (TURN)
//
// This server provides:
//   - A standards-compliant TURN server (pion/turn) on UDP/TCP :3478 used as the
//     WebRTC ICE relay fallback when direct P2P is blocked.
//   - An HTTP endpoint that mints ephemeral, coturn-compatible ("REST API")
//     ICE credentials so any standards client (webrtc-rs, flutter_webrtc) can
//     authenticate against the TURN server without a shared static password.
//
// The previous WebSocket application-relay has been removed: WebRTC ICE cannot
// use a ws:// URL, so it provided no real fallback. The TURN server replaces it.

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
	"time"

	"github.com/gorilla/mux"
	"github.com/pion/turn/v4"
)

const (
	defaultTurnSecret = "dev-secret-change-me"
	turnRealm         = "nexus"
	turnPort          = 3478
	credTTLSeconds    = 600
)

// Config holds relay server configuration.
type Config struct {
	HTTPPort   int
	PublicIP   string
	TurnSecret string
	ProdMode   bool
}

var startTime = time.Now()

// longTermCredential computes the coturn-compatible REST credential:
// base64(HMAC-SHA1(secret, username)) where username is "<unixExpiry>:<id>".
// The token endpoint and the TURN AuthHandler MUST use this same function so
// the credential they each derive for a given username agrees.
func longTermCredential(username, secret string) string {
	mac := hmac.New(sha1.New, []byte(secret))
	mac.Write([]byte(username))
	return base64.StdEncoding.EncodeToString(mac.Sum(nil))
}

func envBool(name string) bool {
	v := strings.ToLower(strings.TrimSpace(os.Getenv(name)))
	return v == "1" || v == "true" || v == "yes" || v == "prod" || v == "production"
}

func loadConfigFromEnv() (Config, error) {
	config := Config{
		HTTPPort:   8081,
		PublicIP:   os.Getenv("NEXUS_PUBLIC_IP"),
		TurnSecret: os.Getenv("NEXUS_TURN_SECRET"),
		ProdMode:   envBool("NEXUS_PROD") || strings.EqualFold(os.Getenv("NEXUS_ENV"), "production"),
	}
	if port := os.Getenv("PORT"); port != "" {
		fmt.Sscanf(port, "%d", &config.HTTPPort)
	}
	if config.PublicIP == "" {
		config.PublicIP = "127.0.0.1"
		log.Printf("WARNING: NEXUS_PUBLIC_IP not set — defaulting to 127.0.0.1 (TURN relay only reachable locally)")
	}
	if config.TurnSecret == "" {
		if config.ProdMode {
			return config, fmt.Errorf("NEXUS_TURN_SECRET is required in production")
		}
		config.TurnSecret = defaultTurnSecret
		log.Printf("WARNING: NEXUS_TURN_SECRET not set — using insecure dev secret %q", defaultTurnSecret)
	}
	return config, nil
}

// RelayServer is the HTTP front-end that issues TURN credentials.
type RelayServer struct {
	config Config
}

// RequestRelayToken mints ephemeral ICE-server credentials for a client.
// Returns standard WebRTC ICE-server JSON (urls/username/credential), NOT a
// ws:// relay URL.
func (s *RelayServer) RequestRelayToken(w http.ResponseWriter, r *http.Request) {
	var req struct {
		DeviceID  string `json:"device_id"`
		PublicKey string `json:"public_key"`
	}
	_ = json.NewDecoder(r.Body).Decode(&req)

	id := req.DeviceID
	if id == "" {
		id = "anon"
	}

	expiry := time.Now().Add(credTTLSeconds * time.Second).Unix()
	username := fmt.Sprintf("%d:%s", expiry, id)
	credential := longTermCredential(username, s.config.TurnSecret)

	w.Header().Set("Content-Type", "application/json")
	_ = json.NewEncoder(w).Encode(map[string]any{
		"urls": []string{
			fmt.Sprintf("turn:%s:%d?transport=udp", s.config.PublicIP, turnPort),
			fmt.Sprintf("turn:%s:%d?transport=tcp", s.config.PublicIP, turnPort),
		},
		"username":   username,
		"credential": credential,
		"ttl":        credTTLSeconds,
	})

	log.Printf("ICE credentials issued for device %q (expires %d)", id, expiry)
}

// Status returns relay server status.
func (s *RelayServer) Status(w http.ResponseWriter, r *http.Request) {
	w.Header().Set("Content-Type", "application/json")
	_ = json.NewEncoder(w).Encode(map[string]any{
		"status":    "active",
		"turn_addr": fmt.Sprintf("%s:%d", s.config.PublicIP, turnPort),
		"uptime":    time.Since(startTime).String(),
	})
}

// startTURN brings up the pion TURN server on UDP and TCP :3478.
func (s *RelayServer) startTURN() (*turn.Server, error) {
	relayIP := net.ParseIP(s.config.PublicIP)
	if relayIP == nil {
		return nil, fmt.Errorf("invalid NEXUS_PUBLIC_IP %q", s.config.PublicIP)
	}

	udpListener, err := net.ListenPacket("udp4", fmt.Sprintf("0.0.0.0:%d", turnPort))
	if err != nil {
		return nil, fmt.Errorf("udp listen: %w", err)
	}
	tcpListener, err := net.Listen("tcp4", fmt.Sprintf("0.0.0.0:%d", turnPort))
	if err != nil {
		_ = udpListener.Close()
		return nil, fmt.Errorf("tcp listen: %w", err)
	}

	authHandler := func(username, realm string, srcAddr net.Addr) ([]byte, bool) {
		// Reject expired usernames of the form "<unixExpiry>:<id>".
		if parts := strings.SplitN(username, ":", 2); len(parts) == 2 {
			if exp, perr := strconv.ParseInt(parts[0], 10, 64); perr == nil {
				if time.Now().Unix() > exp {
					log.Printf("TURN auth rejected: expired username %q from %s", username, srcAddr)
					return nil, false
				}
			}
		}
		cred := longTermCredential(username, s.config.TurnSecret)
		return turn.GenerateAuthKey(username, realm, cred), true
	}

	relayGen := &turn.RelayAddressGeneratorStatic{
		RelayAddress: relayIP,
		Address:      "0.0.0.0",
	}

	return turn.NewServer(turn.ServerConfig{
		Realm:       turnRealm,
		AuthHandler: authHandler,
		EventHandler: turn.EventHandler{
			OnAllocationCreated: func(srcAddr, dstAddr net.Addr, protocol, username, realm string, relayAddr net.Addr, requestedPort int) {
				log.Printf("Allocation created: src=%s dst=%s protocol=%s username=%q realm=%q relay=%s requested_port=%d",
					srcAddr, dstAddr, protocol, username, realm, relayAddr, requestedPort)
			},
			OnAllocationDeleted: func(srcAddr, dstAddr net.Addr, protocol, username, realm string) {
				log.Printf("Allocation deleted: src=%s dst=%s protocol=%s username=%q realm=%q",
					srcAddr, dstAddr, protocol, username, realm)
			},
		},
		PacketConnConfigs: []turn.PacketConnConfig{{
			PacketConn:            udpListener,
			RelayAddressGenerator: relayGen,
		}},
		ListenerConfigs: []turn.ListenerConfig{{
			Listener:              tcpListener,
			RelayAddressGenerator: relayGen,
		}},
	})
}

func main() {
	config, err := loadConfigFromEnv()
	if err != nil {
		log.Fatal(err)
	}

	server := &RelayServer{config: config}

	turnServer, err := server.startTURN()
	if err != nil {
		log.Fatalf("Failed to start TURN server: %v", err)
	}
	defer turnServer.Close()
	log.Printf("TURN server listening on UDP/TCP :%d (relay IP %s, realm %q)", turnPort, config.PublicIP, turnRealm)

	router := mux.NewRouter()
	api := router.PathPrefix("/api/v1").Subrouter()
	api.HandleFunc("/relay/token", server.RequestRelayToken).Methods("POST")
	api.HandleFunc("/relay/status", server.Status).Methods("GET")
	router.HandleFunc("/health", func(w http.ResponseWriter, r *http.Request) {
		w.WriteHeader(http.StatusOK)
	})

	addr := fmt.Sprintf(":%d", config.HTTPPort)
	log.Printf("Relay HTTP API starting on %s", addr)
	if err := http.ListenAndServe(addr, router); err != nil {
		log.Fatalf("HTTP server failed: %v", err)
	}
}
