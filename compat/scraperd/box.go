package main

import (
	"fmt"
	"os"
	"path/filepath"
	"regexp"
	"strings"
	"syscall"

	"github.com/landlock-lsm/go-landlock/landlock"
	ll "github.com/landlock-lsm/go-landlock/landlock/syscall"
)

var requires = regexp.MustCompile(`(?m)^#\s*requires:\s*(.+)$`)

// needs adds a scraper's folder and those of the shared libraries it declares, and theirs.
func needs(root, name string, seen map[string]bool) {
	dir := filepath.Join(root, name)
	if name != filepath.Base(name) || seen[dir] {
		return
	}
	if i, err := os.Stat(dir); err != nil || !i.IsDir() {
		return
	}
	seen[dir] = true
	files, _ := filepath.Glob(filepath.Join(dir, "*.yml"))
	for _, f := range append(files, filepath.Join(dir, "package")) {
		b, _ := os.ReadFile(f)
		for _, m := range requires.FindAllStringSubmatch(string(b), -1) {
			for _, n := range strings.Split(m[1], ",") {
				needs(root, strings.TrimSpace(n), seen)
			}
		}
	}
}

// boxedPython is what the engine starts instead of Python: it gives up access to everything but
// the scraper it was started for, then becomes Python. The limits hold for all it starts in turn.
func boxedPython() error {
	dir, err := os.Getwd()
	if err != nil {
		return err
	}
	root := filepath.Dir(dir)
	seen := map[string]bool{}
	needs(root, filepath.Base(dir), seen)
	rules := []landlock.Rule{
		landlock.RODirs("/usr", "/lib", "/lib64", "/etc", "/bin").IgnoreIfMissing(),
		landlock.RWFiles("/dev/null", "/dev/urandom", "/dev/random").IgnoreIfMissing(),
		landlock.RWDirs("/tmp"),
		// Python lists the folder to find the libraries. This shows names, not contents.
		landlock.PathAccess(landlock.AccessFSSet(ll.AccessFSReadDir), root),
	}
	for d := range seen {
		rules = append(rules, landlock.RWDirs(d))
	}
	if err := landlock.V3.RestrictPaths(rules...); err != nil {
		return fmt.Errorf("can't isolate the scraper, so it was not started: %w", err)
	}
	const python = "/usr/local/bin/python3"
	return syscall.Exec(python, append([]string{python}, os.Args[1:]...), os.Environ())
}
