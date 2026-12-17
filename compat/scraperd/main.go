// scraperd runs Stash's own scraper engine as a long-lived helper process. It reads one JSON
// request per line on stdin and writes one JSON answer per line on stdout, in any order.
// It knows nothing about the library: matching names to our records is the server's job.
package main

import (
	"bufio"
	"context"
	"encoding/json"
	"errors"
	"flag"
	"fmt"
	"os"
	"path/filepath"
	"sync"
	"time"

	"github.com/stashapp/stash/pkg/logger"
	"github.com/stashapp/stash/pkg/models"
	"github.com/stashapp/stash/pkg/scraper"
)

type config struct{ dir, python, proxy, cdp string }

func (c config) GetScraperUserAgent() string            { return "" }
func (c config) GetScrapersPath() string                { return c.dir }
func (c config) GetScraperCDPPath() string              { return c.cdp }
func (c config) GetScraperCertCheck() bool              { return true }
func (c config) GetPythonPath() string                  { return c.python }
func (c config) GetProxy() string                       { return c.proxy }
func (c config) GetScraperExcludeTagPatterns() []string { return nil }

// An empty library, so that the engine returns what the site says and nothing else. The
// embedded interfaces are nil: calling anything beyond the lookups below is a bug.
type noTxn struct{}

func (noTxn) Begin(c context.Context, _ bool) (context.Context, error) { return c, nil }
func (noTxn) Commit(context.Context) error                             { return nil }
func (noTxn) Rollback(context.Context) error                           { return nil }
func (noTxn) IsLocked(error) bool                                      { return false }
func (noTxn) WithDatabase(c context.Context) (context.Context, error)  { return c, nil }

type noTags struct{ scraper.TagFinder }

func (noTags) FindByName(context.Context, string, bool) (*models.Tag, error)      { return nil, nil }
func (noTags) FindByAlias(context.Context, string, bool) (*models.Tag, error)     { return nil, nil }
func (noTags) FindByNames(context.Context, []string, bool) ([]*models.Tag, error) { return nil, nil }
func (noTags) FindByStashID(context.Context, models.StashID) ([]*models.Tag, error) {
	return nil, nil
}
func (noTags) Query(context.Context, *models.TagFilterType, *models.FindFilterType) ([]*models.Tag, int, error) {
	return nil, 0, nil
}

type noPerformers struct{ scraper.PerformerFinder }

func (noPerformers) FindByNames(context.Context, []string, bool) ([]*models.Performer, error) {
	return nil, nil
}
func (noPerformers) FindByStashID(context.Context, models.StashID) ([]*models.Performer, error) {
	return nil, nil
}
func (noPerformers) Query(context.Context, *models.PerformerFilterType, *models.FindFilterType) ([]*models.Performer, int, error) {
	return nil, 0, nil
}

type noStudios struct{ scraper.StudioFinder }

func (noStudios) FindByStashID(context.Context, models.StashID) ([]*models.Studio, error) {
	return nil, nil
}
func (noStudios) Query(context.Context, *models.StudioFilterType, *models.FindFilterType) ([]*models.Studio, int, error) {
	return nil, 0, nil
}

type noGroups struct{}

func (noGroups) FindByNames(context.Context, []string, bool) ([]*models.Group, error) {
	return nil, nil
}

type request struct {
	ID      json.RawMessage `json:"id"`
	Scraper string          `json:"scraper"` // the folder it lives in
	Type    string          `json:"type"`    // SCENE, PERFORMER, GALLERY, GROUP or IMAGE
	URL     string          `json:"url,omitempty"`
	Name    string          `json:"name,omitempty"`
	File    string          `json:"file,omitempty"` // the scraper's id, needed for searches by name
}
type response struct {
	ID     json.RawMessage `json:"id"`
	Result any             `json:"result,omitempty"`
	Error  string          `json:"error,omitempty"`
	Ms     int64           `json:"ms"`
}

type server struct {
	config config
	mu     sync.Mutex
	caches map[string]*scraper.Cache
}

// Each scraper gets an engine of its own. With all of them in one, Stash picks at random when
// several handle the same address.
func (s *server) cache(name string) (*scraper.Cache, error) {
	s.mu.Lock()
	defer s.mu.Unlock()
	if c := s.caches[name]; c != nil {
		return c, nil
	}
	if name == "" || name != filepath.Base(name) || name[0] == '.' {
		return nil, fmt.Errorf("bad scraper name %q", name)
	}
	cfg := s.config
	cfg.dir = filepath.Join(cfg.dir, name)
	if _, err := os.Stat(cfg.dir); err != nil {
		return nil, fmt.Errorf("scraper %q is not installed", name)
	}
	c := scraper.NewCache(cfg, scraper.Repository{TxnManager: noTxn{}, TagFinder: noTags{}, PerformerFinder: noPerformers{}, StudioFinder: noStudios{}, GroupFinder: noGroups{}})
	c.ReloadScrapers()
	s.caches[name] = c
	return c, nil
}

func (s *server) run(r request) (result any, err error) {
	defer func() {
		if p := recover(); p != nil {
			err = fmt.Errorf("the scraper engine crashed: %v", p)
		}
	}()
	c, err := s.cache(r.Scraper)
	if err != nil {
		return nil, err
	}
	ctx, cancel := context.WithTimeout(context.Background(), 90*time.Second)
	defer cancel()
	ty := scraper.ScrapeContentType(r.Type)
	if r.Name != "" {
		return c.ScrapeName(ctx, r.File, r.Name, ty)
	}
	if r.URL == "" {
		return nil, errors.New("give a url or a name")
	}
	return c.ScrapeURL(ctx, r.URL, ty)
}

func main() {
	if filepath.Base(os.Args[0]) == "boxed-python" {
		fmt.Fprintln(os.Stderr, boxedPython())
		os.Exit(1)
	}
	var c config
	flag.StringVar(&c.dir, "scrapers", "/scrapers", "folder with one folder per scraper")
	flag.StringVar(&c.python, "python", "/usr/local/bin/boxed-python", "python to run scripts with")
	flag.StringVar(&c.proxy, "proxy", os.Getenv("HTTPS_PROXY"), "proxy for scrapers that imitate a browser")
	flag.StringVar(&c.cdp, "cdp", "", "Chrome to use for scrapers that need one")
	parallel := flag.Int("parallel", 8, "requests at once")
	flag.Parse()

	s := &server{config: c, caches: map[string]*scraper.Cache{}}
	out := json.NewEncoder(os.Stdout)
	// Messages, also those of scripts, are printed. Keep them out of the answers.
	os.Stdout = os.Stderr
	logger.Logger = &logger.BasicLogger{}
	var outMu sync.Mutex
	var wg sync.WaitGroup
	slots := make(chan struct{}, *parallel)
	in := bufio.NewScanner(os.Stdin)
	in.Buffer(nil, 16<<20)
	for in.Scan() {
		var r request
		if err := json.Unmarshal(in.Bytes(), &r); err != nil {
			fmt.Fprintln(os.Stderr, "bad request:", err)
			continue
		}
		slots <- struct{}{}
		wg.Add(1)
		go func() {
			defer func() { <-slots; wg.Done() }()
			t := time.Now()
			a := response{ID: r.ID}
			res, err := s.run(r)
			if a.Ms = time.Since(t).Milliseconds(); err != nil {
				a.Error = err.Error()
			} else {
				a.Result = res
			}
			outMu.Lock()
			defer outMu.Unlock()
			if err := out.Encode(a); err != nil {
				fmt.Fprintln(os.Stderr, "writing the answer:", err)
			}
		}()
	}
	wg.Wait()
}
