package docsfs

import (
	"errors"
	"fmt"
	"io"
	"io/fs"
	"os"
	"path/filepath"
	"sort"
	"strings"
)

// MaxReadBytes caps single-file MCP reads to protect LLM context budgets.
const MaxReadBytes = 32 * 1024

// Store provides sandboxed, read-only access to Markdown and text files under root.
type Store struct {
	root string
}

// New resolves root to a canonical directory path and returns a read-only Store.
func New(root string) (*Store, error) {
	if strings.TrimSpace(root) == "" {
		return nil, errors.New("docs root must not be empty")
	}
	abs, err := filepath.Abs(root)
	if err != nil {
		return nil, fmt.Errorf("resolve docs root: %w", err)
	}
	resolved, err := filepath.EvalSymlinks(abs)
	if err != nil {
		return nil, fmt.Errorf("eval symlinks for docs root: %w", err)
	}
	info, err := os.Stat(resolved)
	if err != nil {
		return nil, fmt.Errorf("stat docs root: %w", err)
	}
	if !info.IsDir() {
		return nil, fmt.Errorf("docs root %q is not a directory", resolved)
	}
	return &Store{root: resolved}, nil
}

// List returns sorted POSIX relative paths for all readable .md and .txt files under root.
func (s *Store) List() ([]string, error) {
	var files []string

	err := filepath.WalkDir(s.root, func(path string, d fs.DirEntry, walkErr error) error {
		if walkErr != nil {
			// Skip unreadable subdirectories without failing the entire listing.
			if d != nil && d.IsDir() {
				return filepath.SkipDir
			}
			return nil
		}

		name := d.Name()
		if d.IsDir() {
			if path != s.root && strings.HasPrefix(name, ".") {
				return filepath.SkipDir
			}
			return nil
		}

		if !d.Type().IsRegular() {
			return nil
		}

		ext := strings.ToLower(filepath.Ext(name))
		if ext != ".md" && ext != ".txt" {
			return nil
		}

		rel, err := filepath.Rel(s.root, path)
		if err != nil {
			return nil
		}
		files = append(files, filepath.ToSlash(rel))
		return nil
	})
	if err != nil {
		return nil, fmt.Errorf("walk docs root: %w", err)
	}

	sort.Strings(files)
	return files, nil
}

// Read returns the contents of relPath inside root, blocking path traversal and symlinks escaping root.
func (s *Store) Read(relPath string) (string, error) {
	trimmed := strings.TrimSpace(relPath)
	if trimmed == "" {
		return "", errors.New("path is required")
	}
	if filepath.IsAbs(trimmed) {
		return "", fmt.Errorf("absolute paths are not allowed: %q", relPath)
	}

	cleaned := filepath.Clean(filepath.FromSlash(trimmed))
	candidate := filepath.Join(s.root, cleaned)

	resolved, err := filepath.EvalSymlinks(candidate)
	if err != nil {
		return "", fmt.Errorf("open %q: %w", relPath, err)
	}

	rel, err := filepath.Rel(s.root, resolved)
	if err != nil {
		return "", fmt.Errorf("resolve relative path: %w", err)
	}
	if rel == "." || rel == ".." || strings.HasPrefix(rel, ".."+string(filepath.Separator)) {
		return "", fmt.Errorf("path %q escapes docs root", relPath)
	}

	info, err := os.Stat(resolved)
	if err != nil {
		return "", fmt.Errorf("stat %q: %w", relPath, err)
	}
	if info.IsDir() {
		return "", fmt.Errorf("path %q is a directory", relPath)
	}

	f, err := os.Open(resolved)
	if err != nil {
		return "", fmt.Errorf("read %q: %w", relPath, err)
	}
	defer f.Close()

	data, err := io.ReadAll(io.LimitReader(f, MaxReadBytes+1))
	if err != nil {
		return "", fmt.Errorf("read %q: %w", relPath, err)
	}

	if len(data) > MaxReadBytes {
		return string(data[:MaxReadBytes]) + fmt.Sprintf("\n\n[truncated at %d bytes]", MaxReadBytes), nil
	}
	return string(data), nil
}
