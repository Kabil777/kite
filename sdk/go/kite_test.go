package kite

import (
	"bytes"
	"encoding/json"
	"strings"
	"testing"
)

func TestServeIOProtocol(t *testing.T) {
	t.Setenv("KITE_PLUGIN_ID", "demo-go")
	input := `{"op":"search","query":"hi","settings":{}}` + "\n" +
		`{"op":"event","result_id":"f1","event":"submit","inputs":{"name":"alice"},"query":""}` + "\n"
	var out bytes.Buffer

	err := ServeIO(strings.NewReader(input), &out,
		func(q string, _ Host) View {
			prev := MarkdownNode("p1", "# "+q)
			r := CopyResult("r1", "Greeting", q)
			r.Preview = &prev
			return View{
				Catalog: &Catalog{Layout: LayoutListDetail, SelectionStyle: SelectionZoom},
				Results: []Result{r},
			}
		},
		func(ev Event, _ Host) Outcome {
			if ev.Name == "submit" {
				return Outcome{Kind: "toast", Title: "Saved " + ev.Inputs["name"]}
			}
			return Outcome{Kind: "ok"}
		},
	)
	if err != nil {
		t.Fatal(err)
	}
	lines := strings.Split(strings.TrimSpace(out.String()), "\n")
	if len(lines) != 2 {
		t.Fatalf("expected 2 lines, got %d", len(lines))
	}
	var resp1, resp2 map[string]any
	_ = json.Unmarshal([]byte(lines[0]), &resp1)
	_ = json.Unmarshal([]byte(lines[1]), &resp2)
	if resp1["catalog"].(map[string]any)["layout"] != "list_detail" {
		t.Fatalf("unexpected catalog: %v", resp1["catalog"])
	}
	if resp2["title"] != "Saved alice" {
		t.Fatalf("unexpected toast: %v", resp2)
	}
}
