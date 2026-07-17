package main

import (
	"encoding/base64"
	"net/http"
	"net/http/httptest"
	"os"
	"strings"
	"testing"
)

func TestLongTermCredentialMatchesTURNRESTShape(t *testing.T) {
	got := longTermCredential("600:device-1", "secret")
	if _, err := base64.StdEncoding.DecodeString(got); err != nil {
		t.Fatalf("credential not base64: %v", err)
	}
	if got != longTermCredential("600:device-1", "secret") {
		t.Fatal("credential must be deterministic")
	}
	if got == longTermCredential("600:device-2", "secret") {
		t.Fatal("credential must bind username")
	}
}

func TestRelayTokenReturnsTURNUrlsAndCredential(t *testing.T) {
	server := &RelayServer{config: Config{PublicIP: "203.0.113.10", TurnSecret: "secret"}}
	req := httptest.NewRequest(http.MethodPost, "/api/v1/relay/token", strings.NewReader(`{"device_id":"dev1"}`))
	rec := httptest.NewRecorder()

	server.RequestRelayToken(rec, req)

	if rec.Code != http.StatusOK {
		t.Fatalf("status = %d", rec.Code)
	}
	body := rec.Body.String()
	for _, want := range []string{"turn:203.0.113.10:3478?transport=udp", "turn:203.0.113.10:3478?transport=tcp", "username", "credential"} {
		if !strings.Contains(body, want) {
			t.Fatalf("token body missing %q: %s", want, body)
		}
	}
}

func TestProdConfigRequiresTurnSecret(t *testing.T) {
	t.Setenv("NEXUS_ENV", "production")
	t.Setenv("NEXUS_PUBLIC_IP", "203.0.113.10")
	os.Unsetenv("NEXUS_TURN_SECRET")

	if _, err := loadConfigFromEnv(); err == nil {
		t.Fatal("production config without NEXUS_TURN_SECRET must fail")
	}
}
