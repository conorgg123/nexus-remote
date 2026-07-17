package main

import (
	"crypto/ed25519"
	"crypto/rand"
	"crypto/sha256"
	"encoding/base64"
	"encoding/json"
	"fmt"
	"log"
	"net/http"
	"os"
	"sort"
	"strings"
	"sync"
	"time"
)

type Device struct {
	ID        string    `json:"id"`
	AccountID string    `json:"account_id"`
	Name      string    `json:"name"`
	PublicKey string    `json:"public_key"`
	Endpoint  string    `json:"endpoint,omitempty"`
	Revoked   bool      `json:"revoked"`
	UpdatedAt time.Time `json:"updated_at"`
}

type Roster struct {
	AccountID string   `json:"account_id"`
	Devices   []Device `json:"devices"`
	Signature string   `json:"signature"`
}

type Server struct {
	mu      sync.RWMutex
	devices map[string]Device
	pub     ed25519.PublicKey
	priv    ed25519.PrivateKey
}

func NewServer() *Server {
	pub, priv, err := ed25519.GenerateKey(rand.Reader)
	if err != nil {
		panic(err)
	}
	return &Server{devices: map[string]Device{}, pub: pub, priv: priv}
}

func (s *Server) routes() http.Handler {
	mux := http.NewServeMux()
	mux.HandleFunc("/health", func(w http.ResponseWriter, _ *http.Request) {
		_, _ = w.Write([]byte("ok"))
	})
	mux.HandleFunc("/api/v1/fabric/public-key", func(w http.ResponseWriter, _ *http.Request) {
		writeJSON(w, map[string]string{"public_key": base64.StdEncoding.EncodeToString(s.pub)})
	})
	mux.HandleFunc("/api/v1/fabric/enroll", s.enroll)
	mux.HandleFunc("/api/v1/fabric/revoke", s.revoke)
	mux.HandleFunc("/api/v1/fabric/roster/", s.roster)
	return mux
}

func (s *Server) enroll(w http.ResponseWriter, r *http.Request) {
	if r.Method != http.MethodPost {
		http.Error(w, "method not allowed", http.StatusMethodNotAllowed)
		return
	}
	var req Device
	if err := json.NewDecoder(http.MaxBytesReader(w, r.Body, 1<<20)).Decode(&req); err != nil {
		http.Error(w, "bad request", http.StatusBadRequest)
		return
	}
	if req.AccountID == "" || req.PublicKey == "" || req.Name == "" {
		http.Error(w, "account_id, name, public_key required", http.StatusBadRequest)
		return
	}
	if req.ID == "" {
		sum := sha256.Sum256([]byte(req.AccountID + ":" + req.PublicKey))
		req.ID = base64.RawURLEncoding.EncodeToString(sum[:12])
	}
	req.UpdatedAt = time.Now().UTC()
	s.mu.Lock()
	s.devices[req.ID] = req
	s.mu.Unlock()
	writeJSON(w, req)
}

func (s *Server) revoke(w http.ResponseWriter, r *http.Request) {
	if r.Method != http.MethodPost {
		http.Error(w, "method not allowed", http.StatusMethodNotAllowed)
		return
	}
	var req struct {
		DeviceID string `json:"device_id"`
	}
	if err := json.NewDecoder(http.MaxBytesReader(w, r.Body, 1<<20)).Decode(&req); err != nil {
		http.Error(w, "bad request", http.StatusBadRequest)
		return
	}
	s.mu.Lock()
	device, ok := s.devices[req.DeviceID]
	if ok {
		device.Revoked = true
		device.UpdatedAt = time.Now().UTC()
		s.devices[req.DeviceID] = device
	}
	s.mu.Unlock()
	if !ok {
		http.Error(w, "not found", http.StatusNotFound)
		return
	}
	writeJSON(w, device)
}

func (s *Server) roster(w http.ResponseWriter, r *http.Request) {
	accountID := strings.TrimPrefix(r.URL.Path, "/api/v1/fabric/roster/")
	if accountID == "" {
		http.Error(w, "account id required", http.StatusBadRequest)
		return
	}
	s.mu.RLock()
	devices := make([]Device, 0)
	for _, device := range s.devices {
		if device.AccountID == accountID && !device.Revoked {
			devices = append(devices, device)
		}
	}
	s.mu.RUnlock()
	sort.Slice(devices, func(i, j int) bool { return devices[i].ID < devices[j].ID })
	payload, _ := json.Marshal(struct {
		AccountID string   `json:"account_id"`
		Devices   []Device `json:"devices"`
	}{AccountID: accountID, Devices: devices})
	roster := Roster{
		AccountID: accountID,
		Devices:   devices,
		Signature: base64.StdEncoding.EncodeToString(ed25519.Sign(s.priv, payload)),
	}
	writeJSON(w, roster)
}

func writeJSON(w http.ResponseWriter, value any) {
	w.Header().Set("Content-Type", "application/json")
	_ = json.NewEncoder(w).Encode(value)
}

func main() {
	port := os.Getenv("PORT")
	if port == "" {
		port = "18082"
	}
	server := NewServer()
	addr := fmt.Sprintf(":%s", port)
	log.Printf("fabric listening on %s", addr)
	log.Fatal(http.ListenAndServe(addr, server.routes()))
}
