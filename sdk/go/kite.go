package kite

import (
	"bufio"
	"encoding/json"
	"io"
	"os"
	"strings"
)

type Layout string

const (
	LayoutList       Layout = "list"
	LayoutGrid       Layout = "grid"
	LayoutStrip      Layout = "strip"
	LayoutListDetail Layout = "list_detail"
	LayoutEmojiGrid  Layout = "emoji_grid"
)

type SelectionStyle string

const (
	SelectionBorder SelectionStyle = "border"
	SelectionFill   SelectionStyle = "fill"
	SelectionZoom   SelectionStyle = "zoom"
)

type Catalog struct {
	Layout         Layout         `json:"layout,omitempty"`
	Placeholder    string         `json:"placeholder,omitempty"`
	Empty          string         `json:"empty,omitempty"`
	Columns        int            `json:"columns,omitempty"`
	CardWidth      int            `json:"card_width,omitempty"`
	CardHeight     int            `json:"card_height,omitempty"`
	Spacing        *int           `json:"spacing,omitempty"`
	ShowSearch     *bool          `json:"show_search,omitempty"`
	ShowFooter     *bool          `json:"show_footer,omitempty"`
	SelectionStyle SelectionStyle `json:"selection_style,omitempty"`
	Filters        []string       `json:"filters,omitempty"`
}

type Node struct {
	Type               string                 `json:"type"`
	ID                 string                 `json:"id"`
	Props              map[string]any         `json:"props,omitempty"`
	Children           []Node                 `json:"children,omitempty"`
	Events             map[string]map[string]any `json:"events,omitempty"`
	AccessibilityLabel string                 `json:"accessibility_label,omitempty"`
}

func MarkdownNode(id, text string) Node {
	return Node{Type: "markdown", ID: id, Props: map[string]any{"text": text}}
}

func LabelNode(id, text string) Node {
	return Node{Type: "label", ID: id, Props: map[string]any{"text": text, "wrap": true}}
}

func ImagePreviewNode(id, source, alt string) Node {
	return Node{Type: "image_preview", ID: id, Props: map[string]any{"source": source, "alt": alt}}
}

func TextInputNode(id, text, placeholder string, password bool) Node {
	return Node{Type: "text_input", ID: id, Props: map[string]any{"text": text, "placeholder": placeholder, "password": password}}
}

func SelectNode(id string, options []string, value string) Node {
	return Node{Type: "select", ID: id, Props: map[string]any{"options": options, "value": value}}
}

func FormNode(id, title, description, submitText string, children ...Node) Node {
	return Node{
		Type:     "form",
		ID:       id,
		Props:    map[string]any{"title": title, "description": description, "submit_text": submitText},
		Children: children,
		Events:   map[string]map[string]any{"submit": {}},
	}
}

func ButtonNode(id, text, variant string) Node {
	return Node{
		Type:   "button",
		ID:     id,
		Props:  map[string]any{"text": text, "variant": variant},
		Events: map[string]map[string]any{"activate": {}},
	}
}

type Result struct {
	ID         string `json:"id"`
	Title      string `json:"title"`
	Subtitle   string `json:"subtitle,omitempty"`
	Icon       string `json:"icon,omitempty"`
	Glyph      string `json:"glyph,omitempty"`
	Keywords   string `json:"keywords,omitempty"`
	Expression string `json:"expression,omitempty"`
	Kind       string `json:"kind"`
	Value      any    `json:"value,omitempty"`
	Tag        string `json:"tag,omitempty"`
	Push       bool   `json:"push,omitempty"`
	Preview    *Node  `json:"preview,omitempty"`
}

func scopedID(rawID string) string {
	if strings.HasPrefix(rawID, "plugin:") {
		return rawID
	}
	pid := os.Getenv("KITE_PLUGIN_ID")
	if pid == "" {
		pid = "plugin"
	}
	return "plugin:" + pid + ":" + rawID
}

func CopyResult(id, title, value string) Result {
	return Result{ID: scopedID(id), Title: title, Icon: "edit-copy", Kind: "copy", Value: value}
}

func ExecResult(id, title string, argv []string) Result {
	return Result{ID: scopedID(id), Title: title, Icon: "utilities-terminal", Kind: "exec", Value: argv}
}

func ActivateResult(id, title string, value any, push bool) Result {
	return Result{
		ID:    scopedID(id),
		Title: title,
		Icon:  "application-x-executable",
		Kind:  "plugin_action",
		Value: map[string]any{"result_id": id, "value": value},
		Push:  push,
	}
}

type MenuAction struct {
	ID          string `json:"id"`
	Title       string `json:"title"`
	Glyph       string `json:"glyph,omitempty"`
	Shortcut    string `json:"shortcut,omitempty"`
	ActionType  string `json:"action_type"`
	ActionValue any    `json:"action_value,omitempty"`
	Push        bool   `json:"push,omitempty"`
}

type View struct {
	Results []Result     `json:"results"`
	Nodes   []Node       `json:"nodes,omitempty"`
	Actions []MenuAction `json:"actions,omitempty"`
	Filters []string     `json:"filters,omitempty"`
	Catalog *Catalog     `json:"catalog,omitempty"`
	Error   *string      `json:"error,omitempty"`
	Toast   *string      `json:"toast,omitempty"`
}

type Outcome struct {
	Kind    string // "ok", "view", "toast"
	View    *View
	Title   string
	Body    string
	IsError bool
}

type Request struct {
	Op       string            `json:"op"`
	Query    string            `json:"query"`
	ResultID string            `json:"result_id"`
	Event    string            `json:"event"`
	Value    any               `json:"value"`
	Inputs   map[string]string `json:"inputs"`
	Settings map[string]any    `json:"settings"`
}

type Host struct {
	PluginID string
	Settings map[string]any
}

type Event struct {
	NodeID string
	Name   string
	Value  any
	Inputs map[string]string
	Query  string
}

func Serve(onSearch func(string, Host) View, onEvent func(Event, Host) Outcome) {
	_ = ServeIO(os.Stdin, os.Stdout, onSearch, onEvent)
}

func ServeIO(r io.Reader, w io.Writer, onSearch func(string, Host) View, onEvent func(Event, Host) Outcome) error {
	pid := os.Getenv("KITE_PLUGIN_ID")
	if pid == "" {
		pid = "plugin"
	}
	scanner := bufio.NewScanner(r)
	scanner.Buffer(make([]byte, 0, 64*1024), 4*1024*1024)

	writeObj := func(obj any) {
		b, err := json.Marshal(obj)
		if err != nil {
			b, _ = json.Marshal(map[string]any{"status": "error", "type": "toast", "title": "Plugin Error", "body": err.Error(), "is_error": true, "error": err.Error()})
		}
		_, _ = w.Write(append(b, '\n'))
	}

	for scanner.Scan() {
		line := strings.TrimSpace(scanner.Text())
		if line == "" {
			continue
		}
		var req Request
		if err := json.Unmarshal([]byte(line), &req); err != nil {
			writeObj(map[string]any{"status": "error", "type": "toast", "title": "Plugin Error", "body": err.Error(), "is_error": true, "error": err.Error()})
			continue
		}
		host := Host{PluginID: pid, Settings: req.Settings}
		if req.Op == "event" {
			if onEvent == nil {
				writeObj(map[string]any{"type": "ok"})
				continue
			}
			evName := req.Event
			if evName == "" {
				if req.ResultID == "catalog" {
					evName = "filter"
				} else {
					evName = "activate"
				}
			}
			out := onEvent(Event{NodeID: req.ResultID, Name: evName, Value: req.Value, Inputs: req.Inputs, Query: req.Query}, host)
			switch out.Kind {
			case "toast":
				writeObj(map[string]any{"type": "toast", "title": out.Title, "body": out.Body, "is_error": out.IsError})
			case "view":
				v := View{}
				if out.View != nil {
					v = *out.View
				}
				if v.Results == nil {
					v.Results = []Result{}
				}
				filters := v.Filters
				if len(filters) == 0 && v.Catalog != nil {
					filters = v.Catalog.Filters
				}
				writeObj(map[string]any{
					"type": "view", "results": v.Results, "nodes": v.Nodes, "actions": v.Actions,
					"filters": filters, "catalog": v.Catalog, "error": v.Error, "toast": v.Toast,
				})
			default:
				writeObj(map[string]any{"type": "ok"})
			}
			continue
		}

		v := View{}
		if onSearch != nil {
			v = onSearch(req.Query, host)
		}
		if v.Results == nil {
			v.Results = []Result{}
		}
		filters := v.Filters
		if len(filters) == 0 && v.Catalog != nil {
			filters = v.Catalog.Filters
		}
		writeObj(map[string]any{
			"status": "ok", "results": v.Results, "nodes": v.Nodes, "actions": v.Actions,
			"filters": filters, "catalog": v.Catalog, "error": v.Error, "toast": v.Toast,
		})
	}
	return scanner.Err()
}
