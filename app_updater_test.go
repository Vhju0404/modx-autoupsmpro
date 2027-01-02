package main

import "testing"

func TestSemverCompareAndPureRustFloor(t *testing.T) {
	v255, ok := parseSemverKey("v2.5.5")
	if !ok || isPureRustMinVer(v255) {
		t.Fatalf("v2.5.5 must be rejected as legacy .NET track")
	}
	v262b, ok := parseSemverKey("v2.6.2-beta")
	if !ok || !isPureRustMinVer(v262b) {
		t.Fatalf("v2.6.2-beta must be valid Pure Rust track")
	}
	v263, ok := parseSemverKey("v2.6.3")
	if !ok || !isSemverNewer(v263, v262b) {
		t.Fatalf("v2.6.3 must be newer than v2.6.2-beta")
	}
	v263b, _ := parseSemverKey("v2.6.3-beta")
	if !isSemverNewer(v263, v263b) {
		t.Fatalf("stable v2.6.3 must be newer than v2.6.3-beta")
	}
}

func TestParsePortalBootstrapUpdatePrefersV263(t *testing.T) {
	raw := []byte(`{
	  "tools": [
	    {
	      "id": "auto-up-sm-pro",
	      "latestVersion": "v2.6.3",
	      "latestAsset": { "downloadUrl": "https://github.com/Vhju0404/modx-autoupsmpro/releases/download/v2.6.3/ModX_HTeam_AutoUpSMPro_v263_Win2012_PureRust.zip", "sizeMB": 36.1 },
	      "releases": [
	        { "tag": "v2.5.5", "asset": { "downloadUrl": "https://github.com/Vhju0404/modx-autoupsmpro/releases/download/v2.5.5/old.zip", "sizeMB": 38.2 } },
	        { "tag": "v2.6.2-beta", "asset": { "downloadUrl": "https://github.com/Vhju0404/modx-autoupsmpro/releases/download/v2.6.2-beta/beta.zip", "sizeMB": 35.9 } }
	      ]
	    }
	  ]
	}`)
	tag, dlURL, sizeMB, _, ok := parsePortalBootstrapUpdate(raw)
	if !ok || tag != "v2.6.3" || sizeMB != "36.10 MB" {
		t.Fatalf("unexpected parse result: ok=%v tag=%q size=%q url=%q", ok, tag, sizeMB, dlURL)
	}
}

func TestParsePortalBootstrapRejectsLegacyOnly(t *testing.T) {
	raw := []byte(`{"tools":[{"id":"auto-up-sm-pro","latestVersion":"v2.5.5","releases":[]}]}`)
	if _, _, _, _, ok := parsePortalBootstrapUpdate(raw); ok {
		t.Fatalf("must reject v2.5.5-only bootstrap payload")
	}
}
