package main

import (
	"encoding/json"
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"
	"time"

	"github.com/gorilla/mux"
)

func TestLookupByPairingCodeReturnsHostPublicKey(t *testing.T) {
	server := NewServer(Config{
		Port:            0,
		PairingCodeTTL:  10 * time.Minute,
		CleanupInterval: time.Minute,
	})

	registerBody := strings.NewReader(`{
		"device_id":"host-12345678",
		"public_key":"host-static-public-key",
		"name":"Host",
		"platform":"macos",
		"local_ip":"192.168.1.20"
	}`)
	registerReq := httptest.NewRequest(http.MethodPost, "/api/v1/devices/register", registerBody)
	registerRes := httptest.NewRecorder()
	server.RegisterDevice(registerRes, registerReq)
	if registerRes.Code != http.StatusOK {
		t.Fatalf("register status = %d", registerRes.Code)
	}

	var registered map[string]any
	if err := json.Unmarshal(registerRes.Body.Bytes(), &registered); err != nil {
		t.Fatal(err)
	}
	code, ok := registered["pairing_code"].(string)
	if !ok || code == "" {
		t.Fatalf("missing pairing_code in register response: %#v", registered)
	}

	lookupReq := httptest.NewRequest(http.MethodGet, "/api/v1/devices/lookup/"+code, nil)
	lookupReq = mux.SetURLVars(lookupReq, map[string]string{"code": code})
	lookupRes := httptest.NewRecorder()
	server.LookupByPairingCode(lookupRes, lookupReq)
	if lookupRes.Code != http.StatusOK {
		t.Fatalf("lookup status = %d", lookupRes.Code)
	}

	var device Device
	if err := json.Unmarshal(lookupRes.Body.Bytes(), &device); err != nil {
		t.Fatal(err)
	}
	if device.PublicKey != "host-static-public-key" {
		t.Fatalf("public_key = %q", device.PublicKey)
	}
	if device.PairingCode != "" {
		t.Fatalf("lookup leaked pairing_code = %q", device.PairingCode)
	}
}

func TestSignalingTokenIssuedAndValidatedForPairedClient(t *testing.T) {
	server := NewServer(Config{
		Port:            0,
		PairingCodeTTL:  10 * time.Minute,
		CleanupInterval: time.Minute,
		SignalingSecret: "test-secret",
	})

	token := server.issueSignalingToken("mobile-123", time.Now().Add(time.Minute))
	if !server.validateSignalingToken("mobile-123", token, time.Now()) {
		t.Fatal("expected signaling token to validate for matching device")
	}
	if server.validateSignalingToken("attacker", token, time.Now()) {
		t.Fatal("token validated for a different device id")
	}
	if server.validateSignalingToken("mobile-123", token, time.Now().Add(2*time.Minute)) {
		t.Fatal("expired token validated")
	}
}

func TestLookupByPairingCodeIssuesClientSignalingToken(t *testing.T) {
	server := NewServer(Config{
		Port:            0,
		PairingCodeTTL:  10 * time.Minute,
		CleanupInterval: time.Minute,
		SignalingSecret: "test-secret",
	})

	registerBody := strings.NewReader(`{
		"device_id":"host-12345678",
		"public_key":"host-static-public-key",
		"name":"Host",
		"platform":"macos"
	}`)
	registerReq := httptest.NewRequest(http.MethodPost, "/api/v1/devices/register", registerBody)
	registerRes := httptest.NewRecorder()
	server.RegisterDevice(registerRes, registerReq)

	var registered map[string]any
	if err := json.Unmarshal(registerRes.Body.Bytes(), &registered); err != nil {
		t.Fatal(err)
	}
	if registered["signaling_token"] == "" {
		t.Fatalf("registration missing host signaling token: %#v", registered)
	}
	code := registered["pairing_code"].(string)

	lookupReq := httptest.NewRequest(http.MethodGet, "/api/v1/devices/lookup/"+code+"?client_id=mobile-123", nil)
	lookupReq = mux.SetURLVars(lookupReq, map[string]string{"code": code})
	lookupRes := httptest.NewRecorder()
	server.LookupByPairingCode(lookupRes, lookupReq)
	if lookupRes.Code != http.StatusOK {
		t.Fatalf("lookup status = %d", lookupRes.Code)
	}

	var device Device
	if err := json.Unmarshal(lookupRes.Body.Bytes(), &device); err != nil {
		t.Fatal(err)
	}
	if device.SignalingToken == "" {
		t.Fatal("lookup did not issue client signaling_token")
	}
	if !server.validateSignalingToken("mobile-123", device.SignalingToken, time.Now()) {
		t.Fatal("lookup signaling token did not validate")
	}
}

func TestSignalingWebSocketRejectsBareDeviceID(t *testing.T) {
	server := NewServer(Config{
		Port:            0,
		PairingCodeTTL:  10 * time.Minute,
		CleanupInterval: time.Minute,
		SignalingSecret: "test-secret",
	})

	req := httptest.NewRequest(http.MethodGet, "/api/v1/signaling/mobile-123", nil)
	req = mux.SetURLVars(req, map[string]string{"id": "mobile-123"})
	res := httptest.NewRecorder()
	server.SignalingWebSocket(res, req)
	if res.Code != http.StatusUnauthorized {
		t.Fatalf("status = %d, want 401", res.Code)
	}
}
