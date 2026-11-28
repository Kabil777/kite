package main

import (
	"fmt"
	"os/exec"
	"strings"

	kite "github.com/Kabil777/kite/sdk/go"
)

type socketEntry struct {
	Proto   string
	Local   string
	Process string
	PID     string
	Raw     string
}

func scanListeningSockets() []socketEntry {
	out, err := exec.Command("ss", "-H", "-tulpn").Output()
	if err != nil {
		return nil
	}
	var entries []socketEntry
	for _, line := range strings.Split(string(out), "\n") {
		fields := strings.Fields(line)
		if len(fields) < 5 {
			continue
		}
		proto := strings.ToUpper(fields[0])
		local := fields[4]
		procInfo := ""
		if len(fields) >= 7 {
			procInfo = strings.Join(fields[6:], " ")
		}
		procName := "unknown"
		pid := ""
		if i := strings.Index(procInfo, "((\""); i >= 0 {
			rest := procInfo[i+3:]
			if q := strings.IndexByte(rest, '"'); q > 0 {
				procName = rest[:q]
			}
			if p := strings.Index(rest, "pid="); p >= 0 {
				pTail := rest[p+4:]
				end := strings.IndexFunc(pTail, func(r rune) bool { return r < '0' || r > '9' })
				if end > 0 {
					pid = pTail[:end]
				} else if len(pTail) > 0 {
					pid = pTail
				}
			}
		}
		entries = append(entries, socketEntry{
			Proto:   proto,
			Local:   local,
			Process: procName,
			PID:     pid,
			Raw:     line,
		})
	}
	return entries
}

func search(query string, _ kite.Host) kite.View {
	q := strings.ToLower(strings.TrimSpace(query))
	sockets := scanListeningSockets()
	var results []kite.Result
	for idx, s := range sockets {
		haystack := strings.ToLower(s.Proto + " " + s.Local + " " + s.Process + " " + s.PID)
		if q != "" && !strings.Contains(haystack, q) {
			continue
		}
		title := fmt.Sprintf("%s · %s", s.Local, s.Process)
		if s.PID != "" {
			title = fmt.Sprintf("%s · %s (pid %s)", s.Local, s.Process, s.PID)
		}
		md := fmt.Sprintf(
			"### %s `%s`\n\n- **Protocol:** `%s`\n- **Local Address:** `%s`\n- **Process:** `%s`\n- **PID:** `%s`\n\n```sh\nss -H -tulpn | grep %s\n```",
			s.Process, s.Local, s.Proto, s.Local, s.Process,
			func() string {
				if s.PID == "" {
					return "n/a (non-root)"
				}
				return s.PID
			}(),
			s.Local,
		)
		prev := kite.MarkdownNode(fmt.Sprintf("prev-%d", idx), md)
		r := kite.CopyResult(fmt.Sprintf("sock-%d", idx), title, s.Local)
		r.Subtitle = s.Proto + " LISTEN · Enter to copy address"
		r.Tag = s.Proto
		r.Glyph = "\uf6ff"
		r.Preview = &prev
		results = append(results, r)
		if len(results) >= 120 {
			break
		}
	}
	return kite.View{
		Catalog: &kite.Catalog{
			Layout:      kite.LayoutListDetail,
			Placeholder: "Filter listening ports, PID, or process…",
			Empty:       "No matching listening sockets",
		},
		Results: results,
	}
}

func main() {
	kite.Serve(search, nil)
}
