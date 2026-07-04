package main

import (
	"crypto/ed25519"
	"crypto/rand"
	"encoding/base64"
	"encoding/json"
	"net/http"
	"sync"
)

type Device struct {
	ID        string `json:"id"`
	Name      string `json:"name"`
	PublicKey string `json:"public_key"`
	Revoked   bool   `json:"revoked"`
}

type Roster struct {
	Devices   []Device `json:"devices"`
	Signature string   `json:"signature"`
}

type Server struct {
	mu      sync.Mutex
	devices map[string]Device
	pub     ed25519.PublicKey
	priv    ed25519.PrivateKey
}

func NewServer() *Server {
	pub, priv, _ := ed25519.GenerateKey(rand.Reader)
	return &Server{devices: map[string]Device{}, pub: pub, priv: priv}
}

func (s *Server) roster() Roster {
	devices := make([]Device, 0, len(s.devices))
	for _, d := range s.devices {
		devices = append(devices, d)
	}
	payload, _ := json.Marshal(devices)
	sig := ed25519.Sign(s.priv, payload)
	return Roster{Devices: devices, Signature: base64.StdEncoding.EncodeToString(sig)}
}

func (s *Server) enroll(w http.ResponseWriter, r *http.Request) {
	var d Device
	if err := json.NewDecoder(r.Body).Decode(&d); err != nil || d.ID == "" || d.PublicKey == "" {
		http.Error(w, "bad device", http.StatusBadRequest)
		return
	}
	s.mu.Lock()
	defer s.mu.Unlock()
	s.devices[d.ID] = d
	json.NewEncoder(w).Encode(s.roster())
}

func (s *Server) revoke(w http.ResponseWriter, r *http.Request) {
	id := r.PathValue("id")
	s.mu.Lock()
	defer s.mu.Unlock()
	d := s.devices[id]
	d.Revoked = true
	s.devices[id] = d
	json.NewEncoder(w).Encode(s.roster())
}

func (s *Server) getRoster(w http.ResponseWriter, r *http.Request) {
	s.mu.Lock()
	defer s.mu.Unlock()
	json.NewEncoder(w).Encode(s.roster())
}

func main() {
	s := NewServer()
	http.HandleFunc("POST /devices", s.enroll)
	http.HandleFunc("POST /devices/{id}/revoke", s.revoke)
	http.HandleFunc("GET /roster", s.getRoster)
	http.ListenAndServe(":18082", nil)
}
