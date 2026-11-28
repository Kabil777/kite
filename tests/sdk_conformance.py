#!/usr/bin/env python3
"""Cross-language conformance test verifying SDK wire compliance against docs/kite-plugin-v2.schema.json."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import zlib

ROOT = Path(__file__).resolve().parents[1]
SCHEMA = json.loads((ROOT / 'docs' / 'kite-plugin-v2.schema.json').read_text(encoding='utf-8'))

SEARCH_PAYLOAD = {'op': 'search', 'query': 'hello', 'settings': {'env': 'prod'}}
EVENT_PAYLOAD = {'op': 'event', 'result_id': 'f1', 'event': 'submit', 'inputs': {'name': 'alice'}, 'query': '', 'settings': {}}


def assert_valid_search(resp: dict, label: str) -> None:
    assert resp.get('status') == 'ok', f'{label}: missing status=ok: {resp}'
    assert isinstance(resp.get('results'), list) and len(resp['results']) >= 1, f'{label}: missing results: {resp}'
    r0 = resp['results'][0]
    assert r0['id'].startswith('plugin:'), f'{label}: result id must be scoped with plugin:: {r0}'
    assert r0['kind'] in SCHEMA['$defs']['ActionKind']['enum'], f'{label}: invalid kind {r0["kind"]}'
    cat = resp.get('catalog')
    if cat is not None:
        if 'layout' in cat:
            assert cat['layout'] in SCHEMA['$defs']['Layout']['enum'], f'{label}: invalid layout {cat}'
        if 'selection_style' in cat:
            assert cat['selection_style'] in SCHEMA['$defs']['SelectionStyle']['enum'], f'{label}: invalid selection_style {cat}'


def assert_valid_event(resp: dict, label: str) -> None:
    assert resp.get('type') in ('ok', 'view', 'toast'), f'{label}: invalid event outcome {resp}'


def test_node():
    if not shutil.which('node'):
        print('[SKIP] node not installed')
        return
    script = (
        f"import {{ serve, Nodes, Results }} from {(ROOT / 'sdk' / 'node' / 'index.mjs').as_uri()!r};\n"
        "serve(\n"
        "  (q) => ({\n"
        "    catalog: { layout: 'list_detail', selection_style: 'zoom' },\n"
        "    results: [Results.copy('n1', 'Node Title', q, { preview: Nodes.markdown('m1', '# ' + q) })],\n"
        "  }),\n"
        "  (ev) => ({ type: 'toast', title: 'Submitted ' + (ev.inputs.name || '') }),\n"
        ");\n"
    )
    proc = subprocess.run(
        ['node', '--input-type=module', '-e', script],
        input=json.dumps(SEARCH_PAYLOAD) + '\n' + json.dumps(EVENT_PAYLOAD) + '\n',
        text=True,
        capture_output=True,
        env={**os.environ, 'KITE_PLUGIN_ID': 'conf-node'},
        timeout=10,
        check=True,
    )
    lines = [json.loads(l) for l in proc.stdout.splitlines() if l.strip()]
    assert len(lines) == 2
    assert_valid_search(lines[0], 'node')
    assert lines[0]['results'][0]['preview']['type'] == 'markdown'
    assert_valid_event(lines[1], 'node')
    assert lines[1]['title'] == 'Submitted alice'
    print('[PASS] Node SDK conformance')


def test_ruby():
    if not shutil.which('ruby'):
        print('[SKIP] ruby not installed')
        return
    code = f"""
require {(str(ROOT / 'sdk' / 'ruby' / 'kite_plugin.rb'))!r}
KitePlugin.serve(
  on_search: ->(q, _h) {{
    KitePlugin.view(
      catalog: KitePlugin.catalog(layout: KitePlugin::Layout::LIST_DETAIL, selection_style: KitePlugin::SelectionStyle::ZOOM),
      results: [KitePlugin.copy_result('r1', 'Ruby Title', q, preview: KitePlugin.markdown_node('m1', "# #{{q}}"))]
    )
  }},
  on_event: ->(ev, _h) {{
    {{ type: 'toast', title: "Submitted #{{ev[:inputs]['name']}}" }}
  }}
)
"""
    proc = subprocess.run(
        ['ruby', '-e', code],
        input=json.dumps(SEARCH_PAYLOAD) + '\n' + json.dumps(EVENT_PAYLOAD) + '\n',
        text=True,
        capture_output=True,
        env={**os.environ, 'KITE_PLUGIN_ID': 'conf-ruby'},
        timeout=10,
        check=True,
    )
    lines = [json.loads(l) for l in proc.stdout.splitlines() if l.strip()]
    assert len(lines) == 2
    assert_valid_search(lines[0], 'ruby')
    assert lines[0]['results'][0]['preview']['type'] == 'markdown'
    assert_valid_event(lines[1], 'ruby')
    assert lines[1]['title'] == 'Submitted alice'
    print('[PASS] Ruby SDK conformance')


def test_go():
    if not shutil.which('go'):
        print('[SKIP] go not installed')
        return
    subprocess.run(['go', 'test', './...'], cwd=ROOT / 'sdk' / 'go', check=True, timeout=30)
    with tempfile.TemporaryDirectory(prefix='kite-go-conf-') as tmp:
        tmp_path = Path(tmp)
        (tmp_path / 'go.mod').write_text(
            f"module conf\ngo 1.21\nrequire github.com/Kabil777/kite/sdk/go v0.0.0\nreplace github.com/Kabil777/kite/sdk/go => {ROOT / 'sdk' / 'go'}\n",
            encoding='utf-8',
        )
        (tmp_path / 'main.go').write_text(
            """package main
import kite "github.com/Kabil777/kite/sdk/go"
func main() {
    kite.Serve(
        func(q string, _ kite.Host) kite.View {
            prev := kite.MarkdownNode("m1", "# " + q)
            r := kite.CopyResult("g1", "Go Title", q)
            r.Preview = &prev
            return kite.View{Catalog: &kite.Catalog{Layout: kite.LayoutListDetail, SelectionStyle: kite.SelectionZoom}, Results: []kite.Result{r}}
        },
        func(ev kite.Event, _ kite.Host) kite.Outcome {
            return kite.Outcome{Kind: "toast", Title: "Submitted " + ev.Inputs["name"]}
        },
    )
}
""",
            encoding='utf-8',
        )
        proc = subprocess.run(
            ['go', 'run', '.'],
            cwd=tmp_path,
            input=json.dumps(SEARCH_PAYLOAD) + '\n' + json.dumps(EVENT_PAYLOAD) + '\n',
            text=True,
            capture_output=True,
            env={**os.environ, 'KITE_PLUGIN_ID': 'conf-go'},
            timeout=30,
            check=True,
        )
        lines = [json.loads(l) for l in proc.stdout.splitlines() if l.strip()]
        assert len(lines) == 2
        assert_valid_search(lines[0], 'go')
        assert lines[0]['results'][0]['preview']['type'] == 'markdown'
        assert_valid_event(lines[1], 'go')
        assert lines[1]['title'] == 'Submitted alice'
    print('[PASS] Go SDK conformance')


def test_rust():
    if not shutil.which('cargo'):
        print('[SKIP] cargo not installed')
        return
    subprocess.run(['cargo', 'test', '--manifest-path', str(ROOT / 'sdk' / 'rust' / 'Cargo.toml')], check=True, timeout=120)
    print('[PASS] Rust SDK unit/serde check')


def test_zig():
    if not shutil.which('zig'):
        print('[SKIP] zig not installed')
        return
    subprocess.run(['zig', 'build', 'test'], cwd=ROOT / 'sdk' / 'zig', check=True, timeout=60)
    with tempfile.TemporaryDirectory(prefix='kite-zig-conf-') as tmp:
        tmp_path = Path(tmp)
        (tmp_path / 'src').mkdir()
        (tmp_path / '.kite-sdk').symlink_to(ROOT / 'sdk' / 'zig')
        fp = (zlib.crc32(b'conf_zig') << 32) | 0x4b495445
        (tmp_path / 'build.zig.zon').write_text(
            f""".{{
    .name = .conf_zig,
    .version = "0.1.0",
    .fingerprint = 0x{fp:x},
    .minimum_zig_version = "0.17.1",
    .dependencies = .{{
        .kite = .{{
            .path = ".kite-sdk",
        }},
    }},
    .paths = .{{"build.zig", "build.zig.zon", "src"}},
}}
""",
            encoding='utf-8',
        )
        (tmp_path / 'build.zig').write_text(
            """const std = @import("std");
pub fn build(b: *std.Build) void {
    const target = b.standardTargetOptions(.{});
    const optimize = b.standardOptimizeOption(.{});
    const kite_dep = b.dependency("kite", .{ .target = target, .optimize = optimize });
    const exe = b.addExecutable(.{
        .name = "conf-zig",
        .root_module = b.createModule(.{
            .root_source_file = b.path("src/main.zig"),
            .target = target,
            .optimize = optimize,
        }),
    });
    exe.root_module.addImport("kite", kite_dep.module("kite"));
    b.installArtifact(exe);
}
""",
            encoding='utf-8',
        )
        (tmp_path / 'src' / 'main.zig').write_text(
            """const std = @import("std");
const kite = @import("kite");

fn onSearch(alloc: std.mem.Allocator, q: []const u8, host: kite.Host) !kite.View {
    const md = try std.fmt.allocPrint(alloc, "# {s}", .{q});
    var item = try kite.copyResult(alloc, host.plugin_id, "z1", "Zig Title", q);
    item.preview = kite.markdownNode("m1", md);
    return .{
        .catalog = .{ .layout = .list_detail, .selection_style = .zoom, .filters = &.{"All"} },
        .results = try kite.dupeResults(alloc, &.{item}),
        .actions = try kite.dupeActions(alloc, &.{
            .{ .id = "a1", .title = "Copy", .action_type = "copy", .action_value = .{ .string = q } },
        }),
    };
}

fn onEvent(alloc: std.mem.Allocator, ev: kite.Event, _: kite.Host) !kite.EventOutcome {
    const name = ev.inputString("name") orelse "";
    return .{ .toast = .{ .title = try std.fmt.allocPrint(alloc, "Submitted {s}", .{name}) } };
}

pub fn main(init: std.process.Init) !void {
    try kite.serve(init, onSearch, onEvent);
}
""",
            encoding='utf-8',
        )
        subprocess.run(['zig', 'build'], cwd=tmp_path, check=True, timeout=60)
        proc = subprocess.run(
            [str(tmp_path / 'zig-out' / 'bin' / 'conf-zig')],
            input=json.dumps(SEARCH_PAYLOAD) + '\n' + json.dumps(EVENT_PAYLOAD) + '\n',
            text=True,
            capture_output=True,
            env={**os.environ, 'KITE_PLUGIN_ID': 'conf-zig'},
            timeout=10,
            check=True,
        )
        lines = [json.loads(l) for l in proc.stdout.splitlines() if l.strip()]
        assert len(lines) == 2, f'zig expected 2 lines, got {lines}'
        assert_valid_search(lines[0], 'zig')
        assert lines[0]['results'][0]['preview']['type'] == 'markdown'
        assert_valid_event(lines[1], 'zig')
        assert lines[1]['title'] == 'Submitted alice'
    print('[PASS] Zig SDK conformance')


if __name__ == '__main__':
    test_node()
    test_ruby()
    test_go()
    test_rust()
    test_zig()
    print('All available SDK conformance checks passed!')
