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
	"io"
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
	TokenSecret     string        `json:"-"`
	AllowedOrigins  []string      `json:"-"`
	StorePath       string        `json:"-"`
	MaxBodyBytes    int64         `json:"-"`
	ProdMode        bool          `json:"-"`
	TLSCertFile     string        `json:"-"`
	TLSKeyFile      string        `json:"-"`
}

// Device represents a registered device
type Device struct {
	ID             string    `json:"id"`
	PublicKey      string    `json:"public_key"`
	PairingCode    string    `json:"pairing_code,omitempty"`
	SignalingToken string    `json:"signaling_token,omitempty"`
	Name           string    `json:"name"`
	Platform       string    `json:"platform"`
	LocalIP        string    `json:"local_ip,omitempty"`
	Status         string    `json:"status"`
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
	config       Config
	devices      map[string]*Device         // by device ID
	byPairing    map[string]*Device         // by pairing code
	conns        map[string]*websocket.Conn // WebSocket connections by device ID
	lookupLimits map[string]*rateWindow
	mu           sync.RWMutex
	upgrader     websocket.Upgrader
}

type rateWindow struct {
	count       int
	windowStart time.Time
	lockedUntil time.Time
}

type persistedState struct {
	Devices []*Device `json:"devices"`
}

const (
	defaultTokenSecret = "dev-rendezvous-secret-change-me"
	signalingTokenTTL  = 24 * time.Hour
	lookupLimitWindow  = time.Minute
	lookupLimitMax     = 6
	maxBodyBytes       = 1 << 20
)

// NewServer creates a new rendezvous server
func NewServer(config Config) *Server {
	server := &Server{
		config:       config,
		devices:      make(map[string]*Device),
		byPairing:    make(map[string]*Device),
		conns:        make(map[string]*websocket.Conn),
		lookupLimits: make(map[string]*rateWindow),
		upgrader: websocket.Upgrader{
			CheckOrigin: func(r *http.Request) bool {
				return originAllowed(r.Header.Get("Origin"), config.AllowedOrigins, config.ProdMode)
			},
		},
	}
	if err := server.loadStore(); err != nil {
		log.Printf("WARNING: rendezvous store load failed: %v", err)
	}
	return server
}

func originAllowed(origin string, allowed []string, prod bool) bool {
	if origin == "" {
		return !prod
	}
	for _, item := range allowed {
		if item == "*" || strings.EqualFold(item, origin) {
			return true
		}
	}
	return !prod && (strings.HasPrefix(origin, "http://localhost") ||
		strings.HasPrefix(origin, "http://127.0.0.1"))
}

func (s *Server) limitBody(w http.ResponseWriter, r *http.Request) {
	limit := s.config.MaxBodyBytes
	if limit <= 0 {
		limit = maxBodyBytes
	}
	r.Body = http.MaxBytesReader(w, r.Body, limit)
}

func (s *Server) saveStoreLocked() {
	if s.config.StorePath == "" {
		return
	}
	state := persistedState{Devices: make([]*Device, 0, len(s.devices))}
	for _, device := range s.devices {
		copyDevice := *device
		copyDevice.SignalingToken = ""
		state.Devices = append(state.Devices, &copyDevice)
	}
	tmp := s.config.StorePath + ".tmp"
	file, err := os.Create(tmp)
	if err != nil {
		log.Printf("rendezvous store create failed: %v", err)
		return
	}
	encErr := json.NewEncoder(file).Encode(state)
	closeErr := file.Close()
	if encErr != nil || closeErr != nil {
		log.Printf("rendezvous store write failed: %v %v", encErr, closeErr)
		_ = os.Remove(tmp)
		return
	}
	if err := os.Rename(tmp, s.config.StorePath); err != nil {
		log.Printf("rendezvous store rename failed: %v", err)
	}
}

func (s *Server) loadStore() error {
	if s.config.StorePath == "" {
		return nil
	}
	file, err := os.Open(s.config.StorePath)
	if err != nil {
		if os.IsNotExist(err) {
			return nil
		}
		return err
	}
	defer file.Close()
	var state persistedState
	if err := json.NewDecoder(file).Decode(&state); err != nil && err != io.EOF {
		return err
	}
	now := time.Now()
	for _, device := range state.Devices {
		if device == nil || device.ID == "" {
			continue
		}
		s.devices[device.ID] = device
		if device.PairingCode != "" && now.Before(device.ExpiresAt) {
			s.byPairing[strings.ToUpper(device.PairingCode)] = device
		}
	}
	return nil
}

func signToken(deviceID, secret string, expiresAt time.Time) string {
	exp := expiresAt.Unix()
	payload := fmt.Sprintf("%s:%d", deviceID, exp)
	mac := hmac.New(sha256.New, []byte(secret))
	mac.Write([]byte(payload))
	sig := base64.RawURLEncoding.EncodeToString(mac.Sum(nil))
	return fmt.Sprintf("%s:%s", payload, sig)
}

func verifyToken(token, deviceID, secret string, now time.Time) bool {
	parts := strings.Split(token, ":")
	if len(parts) != 3 || parts[0] != deviceID {
		return false
	}
	expiresUnix, err := strconv.ParseInt(parts[1], 10, 64)
	if err != nil {
		return false
	}
	if now.Unix() > expiresUnix {
		return false
	}
	want := signToken(deviceID, secret, time.Unix(expiresUnix, 0))
	return hmac.Equal([]byte(want), []byte(token))
}

func clientIP(r *http.Request) string {
	if forwarded := r.Header.Get("X-Forwarded-For"); forwarded != "" {
		return strings.TrimSpace(strings.Split(forwarded, ",")[0])
	}
	host := r.RemoteAddr
	if i := strings.LastIndex(host, ":"); i > 0 {
		return host[:i]
	}
	return host
}

func shortID(id string) string {
	if len(id) <= 8 {
		return id
	}
	return id[:8]
}

func (s *Server) lookupBlocked(key string, now time.Time) bool {
	limit := s.lookupLimits[key]
	return limit != nil && now.Before(limit.lockedUntil)
}

func (s *Server) recordLookupFailure(key string, now time.Time) {
	limit := s.lookupLimits[key]
	if limit == nil || now.Sub(limit.windowStart) > lookupLimitWindow {
		limit = &rateWindow{windowStart: now}
		s.lookupLimits[key] = limit
	}
	limit.count++
	if limit.count >= lookupLimitMax {
		limit.lockedUntil = now.Add(time.Duration(limit.count-lookupLimitMax+1) * lookupLimitWindow)
	}
}

func (s *Server) clearLookupFailures(keys ...string) {
	for _, key := range keys {
		delete(s.lookupLimits, key)
	}
}

// RegisterDevice handles device registration (Task 020)
func (s *Server) RegisterDevice(w http.ResponseWriter, r *http.Request) {
	s.limitBody(w, r)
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
	s.saveStoreLocked()
	s.mu.Unlock()

	log.Printf("Device registered: %s (code: %s)", shortID(req.DeviceID), pairingCode)
	signalingToken := signToken(req.DeviceID, s.config.TokenSecret, time.Now().Add(signalingTokenTTL))

	w.Header().Set("Content-Type", "application/json")
	json.NewEncoder(w).Encode(map[string]interface{}{
		"success":         true,
		"pairing_code":    pairingCode,
		"expires_in":      int(s.config.PairingCodeTTL.Seconds()),
		"signaling_token": signalingToken,
	})
}

// LookupByPairingCode handles device lookup (Task 021)
func (s *Server) LookupByPairingCode(w http.ResponseWriter, r *http.Request) {
	vars := mux.Vars(r)
	code := strings.ToUpper(vars["code"])
	ipKey := "ip:" + clientIP(r)
	codeKey := "code:" + code
	now := time.Now()

	s.mu.RLock()
	blocked := s.lookupBlocked(ipKey, now) || s.lookupBlocked(codeKey, now)
	device, exists := s.byPairing[code]
	s.mu.RUnlock()

	if blocked {
		http.Error(w, "Too many pairing attempts", http.StatusTooManyRequests)
		return
	}

	if !exists {
		s.mu.Lock()
		s.recordLookupFailure(ipKey, now)
		s.recordLookupFailure(codeKey, now)
		s.mu.Unlock()
		http.Error(w, "Device not found", http.StatusNotFound)
		return
	}

	if time.Now().After(device.ExpiresAt) {
		s.mu.Lock()
		s.recordLookupFailure(ipKey, now)
		s.recordLookupFailure(codeKey, now)
		s.mu.Unlock()
		http.Error(w, "Pairing code expired", http.StatusGone)
		return
	}
	s.mu.Lock()
	s.clearLookupFailures(ipKey, codeKey)
	s.mu.Unlock()

	log.Printf("Device lookup: %s via code %s", shortID(device.ID), code)
	clientID := r.URL.Query().Get("client_id")
	signalingToken := ""
	if clientID != "" {
		signalingToken = signToken(clientID, s.config.TokenSecret, now.Add(signalingTokenTTL))
	}

	response := Device{
		ID:             device.ID,
		PublicKey:      device.PublicKey,
		PairingCode:    code,
		SignalingToken: signalingToken,
		Name:           device.Name,
		Platform:       device.Platform,
		LocalIP:        device.LocalIP,
		Status:         device.Status,
		LastSeen:       device.LastSeen,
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
	s.saveStoreLocked()
	s.mu.Unlock()

	w.Header().Set("Content-Type", "application/json")
	json.NewEncoder(w).Encode(Device{
		ID:        device.ID,
		PublicKey: device.PublicKey,
		Name:      device.Name,
		Platform:  device.Platform,
		LocalIP:   device.LocalIP,
		Status:    device.Status,
		LastSeen:  device.LastSeen,
	})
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
		s.saveStoreLocked()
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
	token := r.URL.Query().Get("token")
	if token == "" || !verifyToken(token, deviceID, s.config.TokenSecret, time.Now()) {
		http.Error(w, "Unauthorized signaling token", http.StatusUnauthorized)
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

	log.Printf("WebSocket connected: %s", shortID(deviceID))

	defer func() {
		conn.Close()
		s.mu.Lock()
		delete(s.conns, deviceID)
		if device, ok := s.devices[deviceID]; ok {
			device.Status = "offline"
		}
		s.mu.Unlock()
		log.Printf("WebSocket disconnected: %s", shortID(deviceID))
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
		if len(message) > int(s.config.MaxBodyBytes) && s.config.MaxBodyBytes > 0 {
			log.Printf("Signaling message too large from %s", shortID(deviceID))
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
			log.Printf("Target device not connected: %s", shortID(msg.To))
		}
	}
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
		s.saveStoreLocked()
		s.mu.Unlock()
	}
}

// generatePairingCode creates a 6-character code using an unambiguous alphabet.
func generatePairingCode() string {
	const charset = "23456789ABCDEFGHJKLMNPQRSTUVWXYZ"
	code := make([]byte, 6)
	randomBytes := make([]byte, 6)
	rand.Read(randomBytes)
	for i := range code {
		code[i] = charset[randomBytes[i]%byte(len(charset))]
	}
	return string(code)
}

func envBool(name string) bool {
	v := strings.ToLower(strings.TrimSpace(os.Getenv(name)))
	return v == "1" || v == "true" || v == "yes" || v == "prod" || v == "production"
}

func envList(name string) []string {
	raw := os.Getenv(name)
	if raw == "" {
		return nil
	}
	parts := strings.Split(raw, ",")
	out := make([]string, 0, len(parts))
	for _, part := range parts {
		part = strings.TrimSpace(part)
		if part != "" {
			out = append(out, part)
		}
	}
	return out
}

var startTime = time.Now()

func main() {
	config := Config{
		Port:            18080,
		PairingCodeTTL:  10 * time.Minute,
		CleanupInterval: 30 * time.Second,
		TokenSecret:     os.Getenv("NEXUS_SIGNALING_SECRET"),
		AllowedOrigins:  envList("NEXUS_ALLOWED_ORIGINS"),
		StorePath:       os.Getenv("NEXUS_RENDEZVOUS_STORE"),
		MaxBodyBytes:    maxBodyBytes,
		ProdMode:        envBool("NEXUS_PROD") || strings.EqualFold(os.Getenv("NEXUS_ENV"), "production"),
		TLSCertFile:     os.Getenv("NEXUS_TLS_CERT_FILE"),
		TLSKeyFile:      os.Getenv("NEXUS_TLS_KEY_FILE"),
	}

	// Override port from environment
	if port := os.Getenv("PORT"); port != "" {
		fmt.Sscanf(port, "%d", &config.Port)
	}
	if config.TokenSecret == "" {
		if config.ProdMode {
			log.Fatal("NEXUS_SIGNALING_SECRET is required in production")
		}
		config.TokenSecret = defaultTokenSecret
		log.Printf("WARNING: NEXUS_SIGNALING_SECRET not set — using insecure dev secret")
	}
	if config.ProdMode && len(config.AllowedOrigins) == 0 {
		log.Fatal("NEXUS_ALLOWED_ORIGINS is required in production")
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

	var err error
	if config.TLSCertFile != "" && config.TLSKeyFile != "" {
		log.Printf("TLS enabled for rendezvous server")
		err = http.ListenAndServeTLS(addr, config.TLSCertFile, config.TLSKeyFile, router)
	} else {
		if config.ProdMode {
			log.Printf("TLS cert/key not set; require TLS-terminating proxy in front of rendezvous")
		}
		err = http.ListenAndServe(addr, router)
	}
	if err != nil {
		log.Fatalf("Server failed: %v", err)
	}
}
