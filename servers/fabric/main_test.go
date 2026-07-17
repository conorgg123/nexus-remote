package main

import (
	"bytes"
	"crypto/ed25519"
	"encoding/base64"
	"encoding/json"
	"net/http"
	"net/http/httptest"
	"testing"
)

func TestEnrollRosterAndRevoke(t *testing.T) {
	server := NewServer()
	ts := httptest.NewServer(server.routes())
	defer ts.Close()

	body := []byte(`{"account_id":"acct","name":"Mac","public_key":"pk1","endpoint":"10.0.0.5:3478"}`)
	resp, err := http.Post(ts.URL+"/api/v1/fabric/enroll", "application/json", bytes.NewReader(body))
	if err != nil || resp.StatusCode != 200 {
		t.Fatalf("enroll failed status=%v err=%v", resp.StatusCode, err)
	}
	var device Device
	if err := json.NewDecoder(resp.Body).Decode(&device); err != nil {
		t.Fatal(err)
	}

	resp, err = http.Get(ts.URL + "/api/v1/fabric/roster/acct")
	if err != nil || resp.StatusCode != 200 {
		t.Fatalf("roster failed status=%v err=%v", resp.StatusCode, err)
	}
	var roster Roster
	if err := json.NewDecoder(resp.Body).Decode(&roster); err != nil {
		t.Fatal(err)
	}
	if len(roster.Devices) != 1 {
		t.Fatalf("want 1 device, got %d", len(roster.Devices))
	}
	payload, _ := json.Marshal(struct {
		AccountID string   `json:"account_id"`
		Devices   []Device `json:"devices"`
	}{AccountID: roster.AccountID, Devices: roster.Devices})
	sig, _ := base64.StdEncoding.DecodeString(roster.Signature)
	if !ed25519.Verify(server.pub, payload, sig) {
		t.Fatal("roster signature invalid")
	}

	revoke := []byte(`{"device_id":"` + device.ID + `"}`)
	resp, err = http.Post(ts.URL+"/api/v1/fabric/revoke", "application/json", bytes.NewReader(revoke))
	if err != nil || resp.StatusCode != 200 {
		t.Fatalf("revoke failed status=%v err=%v", resp.StatusCode, err)
	}
	resp, _ = http.Get(ts.URL + "/api/v1/fabric/roster/acct")
	if err := json.NewDecoder(resp.Body).Decode(&roster); err != nil {
		t.Fatal(err)
	}
	if len(roster.Devices) != 0 {
		t.Fatalf("revoked device remained in roster")
	}
}
