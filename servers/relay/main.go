// Nexus Remote - Relay Server
// Tasks 024-025: Relay server skeleton with authentication
//
// This server provides:
// - Fallback relay when P2P fails (symmetric NAT)
// - Authenticated connections
// - Encrypted relay (E2EE passthrough)

package main

import (
	"crypto/rand"
	"encoding/hex"
	"encoding/json"
	"fmt"
	"io"
	"log"
	"net"
	"net/http"
	"os"
	"sync"
	"time"

	"github.com/gorilla/mux"
	"github.com/gorilla/websocket"
)

// Config holds relay server configuration
type Config struct {
	Port           int    `json:"port"`
	MaxConnections int    `json:"max_connections"`
	TokenSecret    string `json:"token_secret"`
}

// RelaySession represents an active relay session between two peers
type RelaySession struct {
	ID        string
	PeerA     string
	PeerB     string
	ConnA     *websocket.Conn
	ConnB     *websocket.Conn
	CreatedAt time.Time
	BytesA2B  int64
	BytesB2A  int64
	mu        sync.Mutex
}

// RelayServer is the main relay server
type RelayServer struct {
	config    Config
	sessions  map[string]*RelaySession
	pending   map[string]*websocket.Conn // Waiting for peer
	tokens    map[string]time.Time       // Valid auth tokens
	mu        sync.RWMutex
	upgrader  websocket.Upgrader
}

// NewRelayServer creates a new relay server
func NewRelayServer(config Config) *RelayServer {
	return &RelayServer{
		config:   config,
		sessions: make(map[string]*RelaySession),
		pending:  make(map[string]*websocket.Conn),
		tokens:   make(map[string]time.Time),
		upgrader: websocket.Upgrader{
			CheckOrigin: func(r *http.Request) bool { return true },
		},
	}
}

// RequestRelayToken generates an auth token for relay access (Task 025)
func (s *RelayServer) RequestRelayToken(w http.ResponseWriter, r *http.Request) {
	var req struct {
		DeviceID  string `json:"device_id"`
		PublicKey string `json:"public_key"`
	}

	if err := json.NewDecoder(r.Body).Decode(&req); err != nil {
		http.Error(w, "Invalid request", http.StatusBadRequest)
		return
	}

	// Generate token
	tokenBytes := make([]byte, 32)
	rand.Read(tokenBytes)
	token := hex.EncodeToString(tokenBytes)

	// Store token with expiry
	s.mu.Lock()
	s.tokens[token] = time.Now().Add(5 * time.Minute)
	s.mu.Unlock()

	log.Printf("Relay token issued for device: %s", req.DeviceID[:8])

	w.Header().Set("Content-Type", "application/json")
	json.NewEncoder(w).Encode(map[string]interface{}{
		"token":      token,
		"expires_in": 300,
		"relay_url":  fmt.Sprintf("ws://localhost:%d/relay", s.config.Port),
	})
}

// ValidateToken checks if a token is valid
func (s *RelayServer) ValidateToken(token string) bool {
	s.mu.RLock()
	expiry, exists := s.tokens[token]
	s.mu.RUnlock()

	if !exists {
		return false
	}

	if time.Now().After(expiry) {
		s.mu.Lock()
		delete(s.tokens, token)
		s.mu.Unlock()
		return false
	}

	return true
}

// RelayConnect handles WebSocket relay connections (Task 024)
func (s *RelayServer) RelayConnect(w http.ResponseWriter, r *http.Request) {
	// Validate token
	token := r.URL.Query().Get("token")
	if !s.ValidateToken(token) {
		http.Error(w, "Invalid or expired token", http.StatusUnauthorized)
		return
	}

	sessionID := r.URL.Query().Get("session")
	peerID := r.URL.Query().Get("peer")

	if sessionID == "" || peerID == "" {
		http.Error(w, "session and peer parameters required", http.StatusBadRequest)
		return
	}

	conn, err := s.upgrader.Upgrade(w, r, nil)
	if err != nil {
		log.Printf("WebSocket upgrade failed: %v", err)
		return
	}

	s.mu.Lock()
	session, exists := s.sessions[sessionID]

	if !exists {
		// First peer - create session and wait for second
		session = &RelaySession{
			ID:        sessionID,
			PeerA:     peerID,
			ConnA:     conn,
			CreatedAt: time.Now(),
		}
		s.sessions[sessionID] = session
		s.pending[sessionID] = conn
		s.mu.Unlock()

		log.Printf("Relay session created: %s (peer A: %s)", sessionID[:8], peerID[:8])

		// Wait for peer B (with timeout)
		timeout := time.After(30 * time.Second)
		ticker := time.NewTicker(100 * time.Millisecond)
		defer ticker.Stop()

		for {
			select {
			case <-timeout:
				conn.Close()
				s.mu.Lock()
				delete(s.sessions, sessionID)
				delete(s.pending, sessionID)
				s.mu.Unlock()
				log.Printf("Relay session timeout: %s", sessionID[:8])
				return
			case <-ticker.C:
				s.mu.RLock()
				sess := s.sessions[sessionID]
				hasBoth := sess != nil && sess.ConnB != nil
				s.mu.RUnlock()
				if hasBoth {
					goto startRelay
				}
			}
		}
	} else {
		// Second peer - complete session
		session.PeerB = peerID
		session.ConnB = conn
		delete(s.pending, sessionID)
		s.mu.Unlock()

		log.Printf("Relay session complete: %s (peer B: %s)", sessionID[:8], peerID[:8])
	}

startRelay:
	// Start relaying data between peers
	s.mu.RLock()
	session = s.sessions[sessionID]
	s.mu.RUnlock()

	if session == nil || session.ConnA == nil || session.ConnB == nil {
		log.Printf("Invalid session state: %s", sessionID[:8])
		return
	}

	// Determine which peer we are
	var localConn, remoteConn *websocket.Conn
	if peerID == session.PeerA {
		localConn = session.ConnA
		remoteConn = session.ConnB
	} else {
		localConn = session.ConnB
		remoteConn = session.ConnA
	}

	// Relay loop
	for {
		messageType, data, err := localConn.ReadMessage()
		if err != nil {
			if websocket.IsUnexpectedCloseError(err, websocket.CloseGoingAway, websocket.CloseAbnormalClosure) {
				log.Printf("Relay read error: %v", err)
			}
			break
		}

		session.mu.Lock()
		if peerID == session.PeerA {
			session.BytesA2B += int64(len(data))
		} else {
			session.BytesB2A += int64(len(data))
		}
		session.mu.Unlock()

		if err := remoteConn.WriteMessage(messageType, data); err != nil {
			log.Printf("Relay write error: %v", err)
			break
		}
	}

	// Cleanup
	localConn.Close()
	remoteConn.Close()

	s.mu.Lock()
	delete(s.sessions, sessionID)
	s.mu.Unlock()

	log.Printf("Relay session ended: %s (A2B: %d bytes, B2A: %d bytes)",
		sessionID[:8], session.BytesA2B, session.BytesB2A)
}

// TCPRelay for raw TCP relay (alternative to WebSocket)
func (s *RelayServer) TCPRelay(listener net.Listener) {
	pending := make(map[string]net.Conn)
	var mu sync.Mutex

	for {
		conn, err := listener.Accept()
		if err != nil {
			log.Printf("TCP accept error: %v", err)
			continue
		}

		go func(c net.Conn) {
			// Read session ID (first 36 bytes = UUID)
			sessionID := make([]byte, 36)
			if _, err := io.ReadFull(c, sessionID); err != nil {
				c.Close()
				return
			}

			sid := string(sessionID)

			mu.Lock()
			peer, exists := pending[sid]
			if exists {
				delete(pending, sid)
				mu.Unlock()

				// Start bidirectional relay
				go io.Copy(peer, c)
				io.Copy(c, peer)
				c.Close()
				peer.Close()
			} else {
				pending[sid] = c
				mu.Unlock()

				// Wait for peer with timeout
				time.AfterFunc(30*time.Second, func() {
					mu.Lock()
					if p, ok := pending[sid]; ok && p == c {
						delete(pending, sid)
						c.Close()
					}
					mu.Unlock()
				})
			}
		}(conn)
	}
}

// Status returns relay server status
func (s *RelayServer) Status(w http.ResponseWriter, r *http.Request) {
	s.mu.RLock()
	sessionCount := len(s.sessions)
	pendingCount := len(s.pending)
	s.mu.RUnlock()

	w.Header().Set("Content-Type", "application/json")
	json.NewEncoder(w).Encode(map[string]interface{}{
		"status":          "active",
		"active_sessions": sessionCount,
		"pending":         pendingCount,
		"uptime":          time.Since(startTime).String(),
	})
}

// Cleanup removes expired tokens and stale sessions
func (s *RelayServer) Cleanup() {
	ticker := time.NewTicker(time.Minute)
	for range ticker.C {
		now := time.Now()

		s.mu.Lock()
		// Clean expired tokens
		for token, expiry := range s.tokens {
			if now.After(expiry) {
				delete(s.tokens, token)
			}
		}

		// Clean stale pending connections
		for sid, conn := range s.pending {
			session := s.sessions[sid]
			if session != nil && now.Sub(session.CreatedAt) > time.Minute {
				conn.Close()
				delete(s.pending, sid)
				delete(s.sessions, sid)
			}
		}
		s.mu.Unlock()
	}
}

var startTime = time.Now()

func main() {
	config := Config{
		Port:           18081,
		MaxConnections: 1000,
		TokenSecret:    os.Getenv("RELAY_TOKEN_SECRET"),
	}

	if port := os.Getenv("PORT"); port != "" {
		fmt.Sscanf(port, "%d", &config.Port)
	}

	if config.TokenSecret == "" {
		log.Printf("WARNING: RELAY_TOKEN_SECRET not set — use a strong secret in production")
	}

	server := NewRelayServer(config)
	go server.Cleanup()

	// Optional TCP relay
	tcpPort := config.Port + 1
	if listener, err := net.Listen("tcp", fmt.Sprintf(":%d", tcpPort)); err == nil {
		log.Printf("TCP relay listening on :%d", tcpPort)
		go server.TCPRelay(listener)
	}

	router := mux.NewRouter()

	api := router.PathPrefix("/api/v1").Subrouter()
	api.HandleFunc("/relay/token", server.RequestRelayToken).Methods("POST")
	api.HandleFunc("/relay/status", server.Status).Methods("GET")

	router.HandleFunc("/relay", server.RelayConnect)
	router.HandleFunc("/health", func(w http.ResponseWriter, r *http.Request) {
		w.WriteHeader(http.StatusOK)
	})

	addr := fmt.Sprintf(":%d", config.Port)
	log.Printf("Relay server starting on %s", addr)

	if err := http.ListenAndServe(addr, router); err != nil {
		log.Fatalf("Server failed: %v", err)
	}
}
