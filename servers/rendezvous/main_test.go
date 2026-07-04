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
