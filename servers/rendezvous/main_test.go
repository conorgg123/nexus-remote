package main

import (
	"net/http"
	"net/http/httptest"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/gorilla/mux"
)

func TestGeneratePairingCodeUsesUnambiguousAlphabet(t *testing.T) {
	for i := 0; i < 1000; i++ {
		code := generatePairingCode()
		if len(code) != 6 {
			t.Fatalf("code length = %d, want 6", len(code))
		}
		if strings.ContainsAny(code, "01IO") {
			t.Fatalf("code %q contains ambiguous character", code)
		}
	}
}

func testServer(t *testing.T) *Server {
	t.Helper()
	return NewServer(Config{
		PairingCodeTTL:  time.Minute,
		CleanupInterval: time.Minute,
		TokenSecret:     "secret",
		MaxBodyBytes:    maxBodyBytes,
	})
}

func registerDevice(t *testing.T, s *Server) string {
	t.Helper()
	req := httptest.NewRequest(http.MethodPost, "/api/v1/devices/register", strings.NewReader(`{"device_id":"host-1","public_key":"pk","name":"Host","platform":"macos"}`))
	rec := httptest.NewRecorder()
	s.RegisterDevice(rec, req)
	if rec.Code != http.StatusOK {
		t.Fatalf("register status = %d body=%s", rec.Code, rec.Body.String())
	}
	var code string
	for c := range s.byPairing {
		code = c
	}
	if code == "" {
		t.Fatal("no pairing code registered")
	}
	return code
}

func TestSignalingTokenIssuedAtRegisterAndPairingLookup(t *testing.T) {
	s := testServer(t)
	code := registerDevice(t, s)

	req := httptest.NewRequest(http.MethodGet, "/api/v1/devices/lookup/"+code+"?client_id=mobile-1", nil)
	req = mux.SetURLVars(req, map[string]string{"code": code})
	rec := httptest.NewRecorder()
	s.LookupByPairingCode(rec, req)
	if rec.Code != http.StatusOK {
		t.Fatalf("lookup status = %d body=%s", rec.Code, rec.Body.String())
	}
	if !strings.Contains(rec.Body.String(), `"signaling_token"`) {
		t.Fatalf("lookup did not include signaling token: %s", rec.Body.String())
	}
}

func TestSignalingTokenValidation(t *testing.T) {
	token := signToken("mobile-1", "secret", time.Now().Add(time.Hour))

	if !verifyToken(token, "mobile-1", "secret", time.Now()) {
		t.Fatal("valid token rejected")
	}
	if verifyToken(token, "mobile-2", "secret", time.Now()) {
		t.Fatal("token accepted for wrong device")
	}
	if verifyToken(signToken("mobile-1", "secret", time.Now().Add(-time.Hour)), "mobile-1", "secret", time.Now()) {
		t.Fatal("expired token accepted")
	}
}

func TestPairingLookupBruteForceLockout(t *testing.T) {
	s := testServer(t)
	for i := 0; i < lookupLimitMax; i++ {
		req := httptest.NewRequest(http.MethodGet, "/api/v1/devices/lookup/BADBAD", nil)
		req.RemoteAddr = "198.51.100.20:5555"
		req = mux.SetURLVars(req, map[string]string{"code": "BADBAD"})
		rec := httptest.NewRecorder()
		s.LookupByPairingCode(rec, req)
	}

	req := httptest.NewRequest(http.MethodGet, "/api/v1/devices/lookup/BADBAD", nil)
	req.RemoteAddr = "198.51.100.20:5555"
	req = mux.SetURLVars(req, map[string]string{"code": "BADBAD"})
	rec := httptest.NewRecorder()
	s.LookupByPairingCode(rec, req)
	if rec.Code != http.StatusTooManyRequests {
		t.Fatalf("status = %d, want 429", rec.Code)
	}
}

func TestRendezvousStoreSurvivesRestart(t *testing.T) {
	storePath := filepath.Join(t.TempDir(), "rendezvous.json")
	s := NewServer(Config{
		PairingCodeTTL:  time.Minute,
		CleanupInterval: time.Minute,
		TokenSecret:     "secret",
		StorePath:       storePath,
		MaxBodyBytes:    maxBodyBytes,
	})
	code := registerDevice(t, s)

	restarted := NewServer(Config{
		PairingCodeTTL:  time.Minute,
		CleanupInterval: time.Minute,
		TokenSecret:     "secret",
		StorePath:       storePath,
		MaxBodyBytes:    maxBodyBytes,
	})
	if _, ok := restarted.byPairing[code]; !ok {
		t.Fatalf("pairing code %s not restored", code)
	}
}
