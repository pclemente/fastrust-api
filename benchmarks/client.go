// A closed-loop HTTP/1.1 client: one persistent connection per worker.
// Every measured request must return the expected status, media type and JSON.
package main

import (
	"encoding/json"
	"flag"
	"fmt"
	"io"
	"log"
	"math"
	"net/http"
	"os"
	"sort"
	"strings"
	"sync"
	"time"
)

func runOne(client *http.Client, base, endpoint string) error {
	var body io.Reader
	method := "GET"
	if endpoint == "/quotes" {
		method = "POST"
		body = strings.NewReader(`{"copies":2}`)
	}
	req, err := http.NewRequest(method, base+endpoint, body)
	if err != nil {
		return err
	}
	if body != nil {
		req.Header.Set("Content-Type", "application/json")
	}
	resp, err := client.Do(req)
	if err != nil {
		return err
	}
	defer resp.Body.Close()
	data, err := io.ReadAll(io.LimitReader(resp.Body, 4096))
	if err != nil {
		return err
	}
	if resp.StatusCode != 200 || strings.Split(resp.Header.Get("Content-Type"), ";")[0] != "application/json" {
		return fmt.Errorf("unexpected response: %s, %s", resp.Status, resp.Header.Get("Content-Type"))
	}
	if method == "GET" {
		var id uint64
		if json.Unmarshal(data, &id) == nil && id == 42 {
			return nil
		}
	} else {
		var q struct {
			Total    int    `json:"total_cents"`
			Currency string `json:"currency"`
		}
		if json.Unmarshal(data, &q) == nil && q.Total == 900 && q.Currency == "EUR" {
			return nil
		}
	}
	return fmt.Errorf("unexpected body: %q", data)
}

func main() {
	base := flag.String("base", "", "server URL")
	endpoint := flag.String("endpoint", "", "/runs/42 or /quotes")
	concurrency := flag.Int("workers", 16, "concurrent connections")
	warm := flag.Duration("warm", 2*time.Second, "warm-up time")
	duration := flag.Duration("duration", 4*time.Second, "measurement time")
	flag.Parse()
	if *concurrency < 1 || *duration <= 0 || *warm <= 0 || (*endpoint != "/runs/42" && *endpoint != "/quotes") {
		log.Fatal("invalid client parameters")
	}
	samples := make([][]int64, *concurrency)
	var group, ready sync.WaitGroup
	group.Add(*concurrency)
	ready.Add(*concurrency)
	start := make(chan struct{})
	var deadline time.Time
	for i := range *concurrency {
		go func(i int) {
			defer group.Done()
			transport := &http.Transport{DisableCompression: true, MaxConnsPerHost: 1}
			defer transport.CloseIdleConnections()
			client := &http.Client{Transport: transport, Timeout: 5 * time.Second,
				CheckRedirect: func(_ *http.Request, _ []*http.Request) error { return http.ErrUseLastResponse },
			}
			until := time.Now().Add(*warm)
			for time.Now().Before(until) {
				if err := runOne(client, *base, *endpoint); err != nil {
					log.Fatal(err)
				}
			}
			ready.Done()
			<-start
			for t := time.Now(); t.Before(deadline); t = time.Now() {
				if err := runOne(client, *base, *endpoint); err != nil {
					log.Fatal(err)
				}
				samples[i] = append(samples[i], time.Since(t).Nanoseconds())
			}
		}(i)
	}
	ready.Wait()
	begin := time.Now()
	deadline = begin.Add(*duration)
	close(start)
	group.Wait()
	elapsed := time.Since(begin).Seconds()
	var latencies []int64
	for _, worker := range samples {
		latencies = append(latencies, worker...)
	}
	sort.Slice(latencies, func(i, j int) bool { return latencies[i] < latencies[j] })
	percentile := func(p float64) float64 {
		return float64(latencies[int(math.Ceil(p*float64(len(latencies))))-1]) / 1e6
	}
	if err := json.NewEncoder(os.Stdout).Encode(map[string]any{
		"requests": len(latencies), "elapsed_s": elapsed, "req_s": float64(len(latencies)) / elapsed,
		"p50_ms": percentile(.50), "p95_ms": percentile(.95),
	}); err != nil {
		log.Fatal(err)
	}
}
