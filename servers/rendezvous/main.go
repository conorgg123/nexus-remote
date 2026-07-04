// Nexus Remote - Rendezvous Server
// Tasks 019-021: Device registration, lookup by pairing code
//
// This server handles:
// - Device registration with pairing codes
// - Device lookup by pairing code
// - WebRTC signaling coordination

package main

import (
	"crypto/hmac"
	"crypto/rand"
	"crypto/sha256"
	"encoding/base64"
	"encoding/json"
	"fmt"
	"log"
	"net/http"
	"os"
	"strconv"
	"strings"
	"sync"
	"time"

	"github.com/gorilla/mux"
	"github.com/gorilla/websocket"
)

// Config holds server configuration
type Config struct {
	Port            int           `json:"port"`
	PairingCodeTTL  time.Duration `json:"pairing_code_ttl"`
	CleanupInterval time.Duration `json:"cleanup_interval"`
	SignalingSecret string        `json:"signaling_secret"`
}

// Device represents a registered device
type Device struct {
	ID             string    `json:"id"`
	PublicKey      string    `json:"public_key"`
	PairingCode    string    `json:"pairing_code,omitempty"`
	Name           string    `json:"name"`
	Platform       string    `json:"platform"`
	LocalIP        string    `json:"local_ip,omitempty"`
	Status         string    `json:"status"`
	SignalingToken string    `json:"signaling_token,omitempty"`
	RegisteredAt   time.Time `json:"registered_at"`
	LastSeen       time.Time `json:"last_seen"`
	ExpiresAt      time.Time `json:"expires_at,omitempty"`
}

// SignalingMessage for WebRTC signaling
type SignalingMessage struct {
	Type      string          `json:"type"` // offer, answer, ice-candidate
	From      string          `json:"from"`
	To        string          `json:"to"`
	Payload   json.RawMessage `json:"payload"`
	Timestamp time.Time       `json:"timestamp"`
}

// Server is the rendezvous server
type Server struct {
	config    Config
	devices   map[string]*Device         // by device ID
	byPairing map[string]*Device         // by pairing code
	conns     map[string]*websocket.Conn // WebSocket connections by device ID
	mu        sync.RWMutex
	upgrader  websocket.Upgrader
}

// NewServer creates a new rendezvous server
func NewServer(config Config) *Server {
	if config.SignalingSecret == "" {
		config.SignalingSecret = "dev-signaling-secret-change-me"
	}
	return &Server{
		config:    config,
		devices:   make(map[string]*Device),
		byPairing: make(map[string]*Device),
		conns:     make(map[string]*websocket.Conn),
		upgrader: websocket.Upgrader{
			CheckOrigin: func(r *http.Request) bool {
				return true // Allow all origins for development
			},
		},
	}
}

// RegisterDevice handles device registration (Task 020)
func (s *Server) RegisterDevice(w http.ResponseWriter, r *http.Request) {
	var req struct {
		DeviceID  string `json:"device_id"`
		PublicKey string `json:"public_key"`
		Name      string `json:"name"`
		Platform  string `json:"platform"`
		LocalIP   string `json:"local_ip"`
	}

	if err := json.NewDecoder(r.Body).Decode(&req); err != nil {
		http.Error(w, "Invalid request body", http.StatusBadRequest)
		return
	}

	if req.DeviceID == "" || req.PublicKey == "" {
		http.Error(w, "device_id and public_key are required", http.StatusBadRequest)
		return
	}

	// Generate pairing code
	pairingCode := generatePairingCode()

	device := &Device{
		ID:           req.DeviceID,
		PublicKey:    req.PublicKey,
		PairingCode:  pairingCode,
		Name:         req.Name,
		Platform:     req.Platform,
		LocalIP:      req.LocalIP,
		Status:       "online",
		RegisteredAt: time.Now(),
		LastSeen:     time.Now(),
		ExpiresAt:    time.Now().Add(s.config.PairingCodeTTL),
	}

	s.mu.Lock()
	if existing, ok := s.devices[req.DeviceID]; ok && existing.PairingCode != "" {
		delete(s.byPairing, strings.ToUpper(existing.PairingCode))
	}
	s.devices[req.DeviceID] = device
	s.byPairing[strings.ToUpper(pairingCode)] = device
	s.mu.Unlock()

	log.Printf("Device registered: %s (code: %s)", req.DeviceID[:8], pairingCode)

	w.Header().Set("Content-Type", "application/json")
	json.NewEncoder(w).Encode(map[string]interface{}{
		"success":         true,
		"pairing_code":    pairingCode,
		"expires_in":      int(s.config.PairingCodeTTL.Seconds()),
		"signaling_token": s.issueSignalingToken(req.DeviceID, time.Now().Add(s.config.PairingCodeTTL)),
	})
}

// LookupByPairingCode handles device lookup (Task 021)
func (s *Server) LookupByPairingCode(w http.ResponseWriter, r *http.Request) {
	vars := mux.Vars(r)
	code := strings.ToUpper(vars["code"])

	s.mu.RLock()
	device, exists := s.byPairing[code]
	s.mu.RUnlock()

	if !exists {
		http.Error(w, "Device not found", http.StatusNotFound)
		return
	}

	if time.Now().After(device.ExpiresAt) {
		http.Error(w, "Pairing code expired", http.StatusGone)
		return
	}

	log.Printf("Device lookup: %s via code %s", device.ID[:8], code)

	// Return device info (without pairing code)
	response := Device{
		ID:        device.ID,
		PublicKey: device.PublicKey,
		Name:      device.Name,
		Platform:  device.Platform,
		LocalIP:   device.LocalIP,
		Status:    device.Status,
		LastSeen:  device.LastSeen,
	}
	if clientID := r.URL.Query().Get("client_id"); clientID != "" {
		response.SignalingToken = s.issueSignalingToken(clientID, time.Now().Add(s.config.PairingCodeTTL))
	}

	w.Header().Set("Content-Type", "application/json")
	json.NewEncoder(w).Encode(response)
}

// GetDevice returns device info by ID
func (s *Server) GetDevice(w http.ResponseWriter, r *http.Request) {
	vars := mux.Vars(r)
	deviceID := vars["id"]

	s.mu.RLock()
	device, exists := s.devices[deviceID]
	s.mu.RUnlock()

	if !exists {
		http.Error(w, "Device not found", http.StatusNotFound)
		return
	}

	// Update last seen
	s.mu.Lock()
	device.LastSeen = time.Now()
	s.mu.Unlock()

	w.Header().Set("Content-Type", "application/json")
	json.NewEncoder(w).Encode(device)
}

// Heartbeat updates device status
func (s *Server) Heartbeat(w http.ResponseWriter, r *http.Request) {
	vars := mux.Vars(r)
	deviceID := vars["id"]

	s.mu.Lock()
	device, exists := s.devices[deviceID]
	if exists {
		device.LastSeen = time.Now()
		device.Status = "online"
	}
	s.mu.Unlock()

	if !exists {
		http.Error(w, "Device not found", http.StatusNotFound)
		return
	}

	w.WriteHeader(http.StatusOK)
}

// SignalingWebSocket handles WebRTC signaling
func (s *Server) SignalingWebSocket(w http.ResponseWriter, r *http.Request) {
	vars := mux.Vars(r)
	deviceID := vars["id"]
	if !s.validateSignalingToken(deviceID, r.URL.Query().Get("token"), time.Now()) {
		http.Error(w, "signaling token invalid", http.StatusUnauthorized)
		return
	}

	conn, err := s.upgrader.Upgrade(w, r, nil)
	if err != nil {
		log.Printf("WebSocket upgrade failed: %v", err)
		return
	}

	s.mu.Lock()
	s.conns[deviceID] = conn
	s.mu.Unlock()

	log.Printf("WebSocket connected: %s", deviceID[:8])

	defer func() {
		conn.Close()
		s.mu.Lock()
		delete(s.conns, deviceID)
		if device, ok := s.devices[deviceID]; ok {
			device.Status = "offline"
		}
		s.mu.Unlock()
		log.Printf("WebSocket disconnected: %s", deviceID[:8])
	}()

	for {
		_, message, err := conn.ReadMessage()
		if err != nil {
			if websocket.IsUnexpectedCloseError(err, websocket.CloseGoingAway, websocket.CloseAbnormalClosure) {
				log.Printf("WebSocket error: %v", err)
			}
			break
		}

		var msg SignalingMessage
		if err := json.Unmarshal(message, &msg); err != nil {
			log.Printf("Invalid signaling message: %v", err)
			continue
		}

		msg.From = deviceID
		msg.Timestamp = time.Now()

		// Forward to target device
		s.mu.RLock()
		targetConn, exists := s.conns[msg.To]
		s.mu.RUnlock()

		if exists {
			forward, _ := json.Marshal(msg)
			if err := targetConn.WriteMessage(websocket.TextMessage, forward); err != nil {
				log.Printf("Failed to forward message: %v", err)
			}
		} else {
			log.Printf("Target device not connected: %s", msg.To[:8])
		}
	}
}

func (s *Server) issueSignalingToken(deviceID string, expiresAt time.Time) string {
	expiry := expiresAt.Unix()
	body := fmt.Sprintf("%d:%s", expiry, deviceID)
	mac := hmac.New(sha256.New, []byte(s.config.SignalingSecret))
	mac.Write([]byte(body))
	sig := base64.RawURLEncoding.EncodeToString(mac.Sum(nil))
	return fmt.Sprintf("%s:%s", body, sig)
}

func (s *Server) validateSignalingToken(deviceID, token string, now time.Time) bool {
	parts := strings.Split(token, ":")
	if len(parts) != 3 {
		return false
	}
	expiry, err := strconv.ParseInt(parts[0], 10, 64)
	if err != nil || now.Unix() > expiry || parts[1] != deviceID {
		return false
	}
	expected := s.issueSignalingToken(deviceID, time.Unix(expiry, 0))
	return hmac.Equal([]byte(expected), []byte(token))
}

// InfraStatus returns server status
func (s *Server) InfraStatus(w http.ResponseWriter, r *http.Request) {
	s.mu.RLock()
	deviceCount := len(s.devices)
	connCount := len(s.conns)
	s.mu.RUnlock()

	w.Header().Set("Content-Type", "application/json")
	json.NewEncoder(w).Encode(map[string]interface{}{
		"status":             "active",
		"registered_devices": deviceCount,
		"active_connections": connCount,
		"uptime":             time.Since(startTime).String(),
	})
}

// Cleanup removes expired pairing codes
func (s *Server) Cleanup() {
	ticker := time.NewTicker(s.config.CleanupInterval)
	for range ticker.C {
		now := time.Now()
		s.mu.Lock()
		for code, device := range s.byPairing {
			if now.After(device.ExpiresAt) {
				delete(s.byPairing, code)
				device.PairingCode = ""
				log.Printf("Expired pairing code: %s", code)
			}
		}

		// Mark devices as offline if no heartbeat
		for _, device := range s.devices {
			if now.Sub(device.LastSeen) > 2*time.Minute {
				device.Status = "offline"
			} else if now.Sub(device.LastSeen) > 30*time.Second {
				device.Status = "away"
			}
		}
		s.mu.Unlock()
	}
}

// generatePairingCode creates a 6-character alphanumeric code
func generatePairingCode() string {
	const charset = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ"
	code := make([]byte, 6)
	randomBytes := make([]byte, 6)
	rand.Read(randomBytes)
	for i := range code {
		code[i] = charset[randomBytes[i]%byte(len(charset))]
	}
	return string(code)
}

var startTime = time.Now()

func main() {
	config := Config{
		Port:            18080,
		PairingCodeTTL:  10 * time.Minute,
		CleanupInterval: 30 * time.Second,
		SignalingSecret: os.Getenv("NEXUS_SIGNALING_SECRET"),
	}

	// Override port from environment
	if port := os.Getenv("PORT"); port != "" {
		fmt.Sscanf(port, "%d", &config.Port)
	}

	server := NewServer(config)
	go server.Cleanup()

	router := mux.NewRouter()

	// API routes
	api := router.PathPrefix("/api/v1").Subrouter()

	// Device management (Tasks 019-021)
	api.HandleFunc("/devices/register", server.RegisterDevice).Methods("POST")
	api.HandleFunc("/devices/lookup/{code}", server.LookupByPairingCode).Methods("GET")
	api.HandleFunc("/devices/{id}", server.GetDevice).Methods("GET")
	api.HandleFunc("/devices/{id}/heartbeat", server.Heartbeat).Methods("POST")

	// WebRTC signaling
	api.HandleFunc("/signaling/{id}", server.SignalingWebSocket)

	// Infrastructure status
	api.HandleFunc("/infra/status", server.InfraStatus).Methods("GET")

	// Health check
	router.HandleFunc("/health", func(w http.ResponseWriter, r *http.Request) {
		w.WriteHeader(http.StatusOK)
		w.Write([]byte("OK"))
	}).Methods("GET")

	addr := fmt.Sprintf(":%d", config.Port)
	log.Printf("Rendezvous server starting on %s", addr)
	log.Printf("Pairing code TTL: %v", config.PairingCodeTTL)

	if err := http.ListenAndServe(addr, router); err != nil {
		log.Fatalf("Server failed: %v", err)
	}
}
