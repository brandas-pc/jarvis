package docsfs

import (
	"os"
	"path/filepath"
	"slices"
	"strings"
	"testing"
)

func TestStore_ListAndRead(t *testing.T) {
	root := t.TempDir()
	if err := os.MkdirAll(filepath.Join(root, "ai-memory"), 0o755); err != nil {
		t.Fatal(err)
	}
	if err := os.MkdirAll(filepath.Join(root, ".git"), 0o755); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(filepath.Join(root, "ROADMAP.md"), []byte("# Roadmap\nMVP"), 0o644); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(filepath.Join(root, "ai-memory", "ADR-001.md"), []byte("# ADR-001"), 0o644); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(filepath.Join(root, ".git", "HEAD"), []byte("ref: main"), 0o644); err != nil {
		t.Fatal(err)
	}

	store, err := New(root)
	if err != nil {
		t.Fatalf("New failed: %v", err)
	}

	files, err := store.List()
	if err != nil {
		t.Fatalf("List failed: %v", err)
	}
	want := []string{"ROADMAP.md", "ai-memory/ADR-001.md"}
	if !slices.Equal(files, want) {
		t.Fatalf("expected %v, got %v", want, files)
	}

	content, err := store.Read("ai-memory/ADR-001.md")
	if err != nil {
		t.Fatalf("Read failed: %v", err)
	}
	if content != "# ADR-001" {
		t.Fatalf("unexpected content: %q", content)
	}
}

func TestStore_BlocksTraversalAndSymlinkEscape(t *testing.T) {
	parent := t.TempDir()
	root := filepath.Join(parent, "docs")
	if err := os.MkdirAll(root, 0o755); err != nil {
		t.Fatal(err)
	}
	secret := filepath.Join(parent, "secret.txt")
	if err := os.WriteFile(secret, []byte("top-secret"), 0o644); err != nil {
		t.Fatal(err)
	}
	if err := os.Symlink(secret, filepath.Join(root, "escape.md")); err != nil {
		t.Fatal(err)
	}

	store, err := New(root)
	if err != nil {
		t.Fatalf("New failed: %v", err)
	}

	for _, bad := range []string{"", "../secret.txt", "/etc/passwd", "escape.md", "."} {
		if _, err := store.Read(bad); err == nil {
			t.Fatalf("expected Read(%q) to fail", bad)
		}
	}
}

func TestStore_TruncatesLargeFiles(t *testing.T) {
	root := t.TempDir()
	big := strings.Repeat("a", MaxReadBytes+500)
	if err := os.WriteFile(filepath.Join(root, "big.md"), []byte(big), 0o644); err != nil {
		t.Fatal(err)
	}

	store, err := New(root)
	if err != nil {
		t.Fatalf("New failed: %v", err)
	}

	got, err := store.Read("big.md")
	if err != nil {
		t.Fatalf("Read failed: %v", err)
	}
	if !strings.Contains(got, "[truncated at 32768 bytes]") {
		t.Fatalf("expected truncation notice, got length %d", len(got))
	}
}
