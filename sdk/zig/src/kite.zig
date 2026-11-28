const std = @import("std");

pub const Layout = enum {
    list,
    grid,
    strip,
    list_detail,
    emoji_grid,

    pub fn wireName(self: Layout) []const u8 {
        return switch (self) {
            .list => "list",
            .grid => "grid",
            .strip => "strip",
            .list_detail => "list_detail",
            .emoji_grid => "emoji_grid",
        };
    }

    pub fn jsonStringify(self: Layout, jws: anytype) !void {
        try jws.write(self.wireName());
    }
};

pub const SelectionStyle = enum {
    border,
    fill,
    zoom,

    pub fn wireName(self: SelectionStyle) []const u8 {
        return switch (self) {
            .border => "border",
            .fill => "fill",
            .zoom => "zoom",
        };
    }

    pub fn jsonStringify(self: SelectionStyle, jws: anytype) !void {
        try jws.write(self.wireName());
    }
};

pub const Catalog = struct {
    layout: ?Layout = null,
    placeholder: ?[]const u8 = null,
    empty: ?[]const u8 = null,
    columns: ?u16 = null,
    card_width: ?u16 = null,
    card_height: ?u16 = null,
    spacing: ?u16 = null,
    show_search: ?bool = null,
    show_footer: ?bool = null,
    selection_style: ?SelectionStyle = null,
    filters: []const []const u8 = &.{},
};

pub const EventHandler = struct {};

pub const EventMap = struct {
    submit: ?EventHandler = null,
    activate: ?EventHandler = null,
    change: ?EventHandler = null,
};

pub const NodeProps = struct {
    text: ?[]const u8 = null,
    wrap: ?bool = null,
    source: ?[]const u8 = null,
    alt: ?[]const u8 = null,
    placeholder: ?[]const u8 = null,
    password: ?bool = null,
    options: ?[]const []const u8 = null,
    value: ?[]const u8 = null,
    variant: ?[]const u8 = null,
    title: ?[]const u8 = null,
    description: ?[]const u8 = null,
    @"error": ?[]const u8 = null,
    submit_text: ?[]const u8 = null,
    items: ?[]const []const u8 = null,
};

pub const Node = struct {
    type: []const u8,
    id: []const u8,
    props: ?NodeProps = null,
    children: []const Node = &.{},
    events: ?EventMap = null,
    accessibility_label: ?[]const u8 = null,
};

pub fn markdownNode(id: []const u8, text: []const u8) Node {
    return .{ .type = "markdown", .id = id, .props = .{ .text = text } };
}

pub fn labelNode(id: []const u8, text: []const u8) Node {
    return .{ .type = "label", .id = id, .props = .{ .text = text, .wrap = true } };
}

pub fn imagePreviewNode(id: []const u8, source: []const u8, alt: []const u8) Node {
    return .{ .type = "image_preview", .id = id, .props = .{ .source = source, .alt = alt } };
}

pub fn textInputNode(id: []const u8, text: []const u8, placeholder: []const u8, password: bool) Node {
    return .{ .type = "text_input", .id = id, .props = .{ .text = text, .placeholder = placeholder, .password = password } };
}

pub fn selectNode(id: []const u8, options: []const []const u8, value: []const u8) Node {
    return .{ .type = "select", .id = id, .props = .{ .options = options, .value = value } };
}

pub fn buttonNode(id: []const u8, text: []const u8, variant: []const u8) Node {
    return .{
        .type = "button",
        .id = id,
        .props = .{ .text = text, .variant = variant },
        .events = .{ .activate = .{} },
    };
}

pub fn formNode(alloc: std.mem.Allocator, id: []const u8, title: []const u8, description: []const u8, submit_text: []const u8, children: []const Node) !Node {
    return .{
        .type = "form",
        .id = id,
        .props = .{ .title = title, .description = description, .submit_text = submit_text },
        .children = try alloc.dupe(Node, children),
        .events = .{ .submit = .{} },
    };
}

pub fn dupeResults(alloc: std.mem.Allocator, items: []const Result) ![]const Result {
    return alloc.dupe(Result, items);
}

pub fn dupeNodes(alloc: std.mem.Allocator, items: []const Node) ![]const Node {
    return alloc.dupe(Node, items);
}

pub fn dupeActions(alloc: std.mem.Allocator, items: []const MenuAction) ![]const MenuAction {
    return alloc.dupe(MenuAction, items);
}

pub const Result = struct {
    id: []const u8,
    title: []const u8,
    subtitle: []const u8 = "",
    icon: []const u8 = "application-x-executable",
    glyph: []const u8 = "",
    keywords: []const u8 = "",
    expression: []const u8 = "",
    kind: []const u8 = "copy",
    value: std.json.Value = .null,
    tag: []const u8 = "",
    push: bool = false,
    preview: ?Node = null,
};

pub const MenuAction = struct {
    id: []const u8,
    title: []const u8,
    glyph: []const u8 = "",
    shortcut: []const u8 = "",
    action_type: []const u8,
    action_value: std.json.Value = .null,
    push: bool = false,
};

pub fn scopedId(alloc: std.mem.Allocator, plugin_id: []const u8, raw_id: []const u8) ![]const u8 {
    if (std.mem.startsWith(u8, raw_id, "plugin:")) return raw_id;
    const pid = if (plugin_id.len > 0) plugin_id else "plugin";
    return std.fmt.allocPrint(alloc, "plugin:{s}:{s}", .{ pid, raw_id });
}

pub fn copyResult(alloc: std.mem.Allocator, plugin_id: []const u8, raw_id: []const u8, title: []const u8, value: []const u8) !Result {
    return .{
        .id = try scopedId(alloc, plugin_id, raw_id),
        .title = title,
        .icon = "edit-copy",
        .kind = "copy",
        .value = .{ .string = value },
    };
}

pub fn execResult(alloc: std.mem.Allocator, plugin_id: []const u8, raw_id: []const u8, title: []const u8, argv: []const []const u8) !Result {
    var arr = std.json.Array.init(alloc);
    for (argv) |arg| {
        try arr.append(.{ .string = arg });
    }
    return .{
        .id = try scopedId(alloc, plugin_id, raw_id),
        .title = title,
        .icon = "utilities-terminal",
        .kind = "exec",
        .value = .{ .array = arr },
    };
}

pub fn activateResult(alloc: std.mem.Allocator, plugin_id: []const u8, raw_id: []const u8, title: []const u8, value: std.json.Value, push: bool) !Result {
    var obj = std.json.ObjectMap.init(alloc);
    try obj.put("result_id", .{ .string = raw_id });
    try obj.put("value", value);
    return .{
        .id = try scopedId(alloc, plugin_id, raw_id),
        .title = title,
        .icon = "application-x-executable",
        .kind = "plugin_action",
        .value = .{ .object = obj },
        .push = push,
    };
}

pub const View = struct {
    results: []const Result = &.{},
    nodes: []const Node = &.{},
    actions: []const MenuAction = &.{},
    filters: []const []const u8 = &.{},
    catalog: ?Catalog = null,
    @"error": ?[]const u8 = null,
    toast: ?[]const u8 = null,
};

pub const SearchEnvelope = struct {
    status: []const u8 = "ok",
    results: []const Result = &.{},
    nodes: []const Node = &.{},
    actions: []const MenuAction = &.{},
    filters: []const []const u8 = &.{},
    catalog: ?Catalog = null,
    @"error": ?[]const u8 = null,
    toast: ?[]const u8 = null,
};

pub const EventEnvelope = struct {
    type: []const u8 = "ok",
    title: ?[]const u8 = null,
    body: ?[]const u8 = null,
    is_error: ?bool = null,
    results: ?[]const Result = null,
    nodes: ?[]const Node = null,
    actions: ?[]const MenuAction = null,
    filters: ?[]const []const u8 = null,
    catalog: ?Catalog = null,
    @"error": ?[]const u8 = null,
    toast: ?[]const u8 = null,
};

pub const EventOutcome = union(enum) {
    ok,
    toast: struct {
        title: []const u8,
        body: []const u8 = "",
        is_error: bool = false,
    },
    view: View,
};

pub const Host = struct {
    plugin_id: []const u8,
    settings: ?std.json.ObjectMap = null,

    pub fn settingString(self: Host, key: []const u8) ?[]const u8 {
        const s = self.settings orelse return null;
        const val = s.get(key) orelse return null;
        return switch (val) {
            .string => |str| str,
            else => null,
        };
    }
};

pub const Event = struct {
    node_id: []const u8 = "",
    name: []const u8 = "",
    value: std.json.Value = .null,
    inputs: ?std.json.ObjectMap = null,
    query: []const u8 = "",

    pub fn inputString(self: Event, key: []const u8) ?[]const u8 {
        const inp = self.inputs orelse return null;
        const val = inp.get(key) orelse return null;
        return switch (val) {
            .string => |str| str,
            else => null,
        };
    }
};

fn getStrField(obj: std.json.ObjectMap, key: []const u8) []const u8 {
    const val = obj.get(key) orelse return "";
    return switch (val) {
        .string => |s| s,
        else => "",
    };
}

fn scopeResults(alloc: std.mem.Allocator, plugin_id: []const u8, raw_results: []const Result) ![]Result {
    const out = try alloc.alloc(Result, raw_results.len);
    for (raw_results, 0..) |item, i| {
        out[i] = item;
        out[i].id = try scopedId(alloc, plugin_id, item.id);
    }
    return out;
}

fn handleJsonLine(
    a: std.mem.Allocator,
    plugin_id: []const u8,
    line: []const u8,
    writer: *std.Io.Writer,
    comptime onSearch: fn (std.mem.Allocator, []const u8, Host) anyerror!View,
    comptime onEvent: ?fn (std.mem.Allocator, Event, Host) anyerror!EventOutcome,
) !void {
    const parsed = std.json.parseFromSlice(std.json.Value, a, line, .{}) catch {
        try writer.writeAll("{\"status\":\"error\",\"type\":\"toast\",\"title\":\"Plugin Error\",\"body\":\"Invalid JSON\",\"is_error\":true}\n");
        return;
    };
    const root_obj = switch (parsed.value) {
        .object => |o| o,
        else => {
            try writer.writeAll("{\"status\":\"error\",\"type\":\"toast\",\"title\":\"Plugin Error\",\"body\":\"Expected JSON object\",\"is_error\":true}\n");
            return;
        },
    };

    const op = getStrField(root_obj, "op");
    const settings_map: ?std.json.ObjectMap = if (root_obj.get("settings")) |sv| switch (sv) {
        .object => |o| o,
        else => null,
    } else null;
    const host = Host{ .plugin_id = plugin_id, .settings = settings_map };

    if (std.mem.eql(u8, op, "event")) {
        if (onEvent) |evFn| {
            const rid = getStrField(root_obj, "result_id");
            const raw_ev = getStrField(root_obj, "event");
            const ev_name = if (raw_ev.len > 0) raw_ev else if (std.mem.eql(u8, rid, "catalog")) "filter" else "activate";
            const inputs_map: ?std.json.ObjectMap = if (root_obj.get("inputs")) |iv| switch (iv) {
                .object => |o| o,
                else => null,
            } else null;
            const ev = Event{
                .node_id = rid,
                .name = ev_name,
                .value = root_obj.get("value") orelse .null,
                .inputs = inputs_map,
                .query = getStrField(root_obj, "query"),
            };
            const outcome = try evFn(a, ev, host);
            switch (outcome) {
                .ok => try std.json.Stringify.value(EventEnvelope{ .type = "ok" }, .{ .emit_null_optional_fields = false }, writer),
                .toast => |t| try std.json.Stringify.value(EventEnvelope{
                    .type = "toast",
                    .title = t.title,
                    .body = t.body,
                    .is_error = t.is_error,
                }, .{ .emit_null_optional_fields = false }, writer),
                .view => |v| {
                    const scoped = try scopeResults(a, plugin_id, v.results);
                    const filters = if (v.filters.len > 0) v.filters else if (v.catalog) |c| c.filters else &.{};
                    try std.json.Stringify.value(EventEnvelope{
                        .type = "view",
                        .results = scoped,
                        .nodes = v.nodes,
                        .actions = v.actions,
                        .filters = filters,
                        .catalog = v.catalog,
                        .@"error" = v.@"error",
                        .toast = v.toast,
                    }, .{ .emit_null_optional_fields = false }, writer);
                },
            }
            try writer.writeByte('\n');
        } else {
            try writer.writeAll("{\"type\":\"ok\"}\n");
        }
        return;
    }

    const view = try onSearch(a, getStrField(root_obj, "query"), host);
    const scoped = try scopeResults(a, plugin_id, view.results);
    const filters = if (view.filters.len > 0) view.filters else if (view.catalog) |c| c.filters else &.{};
    const env = SearchEnvelope{
        .results = scoped,
        .nodes = view.nodes,
        .actions = view.actions,
        .filters = filters,
        .catalog = view.catalog,
        .@"error" = view.@"error",
        .toast = view.toast,
    };
    try std.json.Stringify.value(env, .{ .emit_null_optional_fields = false }, writer);
    try writer.writeByte('\n');
}

/// Standard entry-loop helper using Zig 0.17 `std.process.Init`.
/// Note: keep stdout clean for NDJSON; log diagnostics with `std.debug.print` (stderr).
pub fn serve(
    init: std.process.Init,
    comptime onSearch: fn (std.mem.Allocator, []const u8, Host) anyerror!View,
    comptime onEvent: ?fn (std.mem.Allocator, Event, Host) anyerror!EventOutcome,
) !void {
    const pid = init.environ_map.get("KITE_PLUGIN_ID") orelse "plugin";
    var in_buf: [64 * 1024]u8 = undefined;
    var out_buf: [64 * 1024]u8 = undefined;
    var stdin_reader: std.Io.File.Reader = .init(.stdin(), init.io, &in_buf);
    var stdout_writer: std.Io.File.Writer = .init(.stdout(), init.io, &out_buf);

    while (true) {
        const line_opt = stdin_reader.interface.takeDelimiter('\n') catch |err| switch (err) {
            error.StreamTooLong => {
                try stdout_writer.interface.writeAll("{\"status\":\"error\",\"type\":\"toast\",\"title\":\"Plugin Error\",\"body\":\"Input line exceeds buffer\",\"is_error\":true}\n");
                try stdout_writer.interface.flush();
                continue;
            },
            else => return err,
        };
        const raw_line = line_opt orelse break;
        const trimmed = std.mem.trim(u8, raw_line, " \r\n\t");
        if (trimmed.len == 0) continue;

        var arena = std.heap.ArenaAllocator.init(init.gpa);
        defer arena.deinit();
        try handleJsonLine(arena.allocator(), pid, trimmed, &stdout_writer.interface, onSearch, onEvent);
        try stdout_writer.interface.flush();
    }
}

test "comptime json serialization and protocol roundtrip" {
    const testSearch = struct {
        fn call(alloc: std.mem.Allocator, q: []const u8, host: Host) !View {
            const title = try std.fmt.allocPrint(alloc, "Zig {s} ({s})", .{ q, host.settingString("env") orelse "dev" });
            var res = try copyResult(alloc, host.plugin_id, "r1", title, q);
            res.preview = markdownNode("m1", "# Preview");
            return .{
                .catalog = .{ .layout = .list_detail, .selection_style = .zoom, .filters = &.{"All"} },
                .results = try dupeResults(alloc, &.{res}),
                .nodes = try dupeNodes(alloc, &.{
                    try formNode(alloc, "f1", "Demo", "Desc", "Save", &.{textInputNode("name", "", "Name", false)}),
                }),
                .actions = try dupeActions(alloc, &.{
                    .{ .id = "a1", .title = "Copy", .action_type = "copy", .action_value = .{ .string = q } },
                }),
            };
        }
    }.call;

    const testEvent = struct {
        fn call(alloc: std.mem.Allocator, ev: Event, _: Host) !EventOutcome {
            const name = ev.inputString("name") orelse "";
            return .{ .toast = .{ .title = try std.fmt.allocPrint(alloc, "Submitted {s}", .{name}) } };
        }
    }.call;

    var arena = std.heap.ArenaAllocator.init(std.testing.allocator);
    defer arena.deinit();
    var out: std.Io.Writer.Allocating = .init(std.testing.allocator);
    defer out.deinit();

    try handleJsonLine(
        arena.allocator(),
        "conf-zig",
        "{\"op\":\"search\",\"query\":\"hello\",\"settings\":{\"env\":\"prod\"}}",
        &out.writer,
        testSearch,
        testEvent,
    );
    try handleJsonLine(
        arena.allocator(),
        "conf-zig",
        "{\"op\":\"event\",\"result_id\":\"f1\",\"event\":\"submit\",\"inputs\":{\"name\":\"alice\"}}",
        &out.writer,
        testSearch,
        testEvent,
    );

    const written = out.written();
    try std.testing.expect(std.mem.indexOf(u8, written, "\"id\":\"plugin:conf-zig:r1\"") != null);
    try std.testing.expect(std.mem.indexOf(u8, written, "\"layout\":\"list_detail\"") != null);
    try std.testing.expect(std.mem.indexOf(u8, written, "\"selection_style\":\"zoom\"") != null);
    try std.testing.expect(std.mem.indexOf(u8, written, "\"type\":\"form\"") != null);
    try std.testing.expect(std.mem.indexOf(u8, written, "\"title\":\"Submitted alice\"") != null);
}
