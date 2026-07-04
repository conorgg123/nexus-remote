package main

import (
	"encoding/json"
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"
)

func TestEnrollAndRevokeSignedRoster(t *testing.T) {
	s := NewServer()
	req := httptest.NewRequest("POST", "/devices", strings.NewReader(`{"id":"phone","name":"Phone","public_key":"abc"}`))
	rec := httptest.NewRecorder()
	s.enroll(rec, req)
	if rec.Code != http.StatusOK {
		t.Fatalf("enroll code %d", rec.Code)
	}
	var roster Roster
	if err := json.Unmarshal(rec.Body.Bytes(), &roster); err != nil {
		t.Fatal(err)
	}
	if len(roster.Devices) != 1 || roster.Signature == "" {
		t.Fatalf("bad roster %#v", roster)
	}

	req = httptest.NewRequest("POST", "/devices/phone/revoke", nil)
	req.SetPathValue("id", "phone")
	rec = httptest.NewRecorder()
	s.revoke(rec, req)
	if !s.devices["phone"].Revoked {
		t.Fatal("device not revoked")
	}
}
