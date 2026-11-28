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
};

pub const MarkdownProps = struct {
    text: []const u8,
};

pub const Node = struct {
    type: []const u8,
    id: []const u8,
    props: MarkdownProps,
};

pub const Result = struct {
    id: []const u8,
    title: []const u8,
    subtitle: []const u8 = "",
    icon: []const u8 = "application-x-executable",
    kind: []const u8 = "copy",
    value: []const u8 = "",
    tag: []const u8 = "",
    push: bool = false,
    preview: ?Node = null,
};

pub const View = struct {
    results: []const Result = &.{},
    nodes: []const Node = &.{},
    catalog: ?Catalog = null,
    @"error": ?[]const u8 = null,
    toast: ?[]const u8 = null,
};

pub const SearchEnvelope = struct {
    status: []const u8 = "ok",
    results: []const Result = &.{},
    nodes: []const Node = &.{},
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
    catalog: ?Catalog = null,
};

pub const Request = struct {
    op: []const u8 = "search",
    query: []const u8 = "",
    result_id: []const u8 = "",
    event: []const u8 = "",
};

/// Compile-time specialized NDJSON serializer + stdio worker loop (`comptime` @typeInfo expansion via std.json).
pub fn serve(
    allocator: std.mem.Allocator,
    comptime onSearch: fn (std.mem.Allocator, []const u8) anyerror!View,
    comptime onEvent: ?fn (std.mem.Allocator, Request) anyerror!EventEnvelope,
) !void {
    const stdin = std.io.getStdIn().reader();
    const stdout = std.io.getStdOut().writer();
    var buf = std.ArrayList(u8).init(allocator);
    defer buf.deinit();

    while (true) {
        buf.clearRetainingCapacity();
        stdin.streamUntilDelimiter(buf.writer(), '\n', 4 * 1024 * 1024) catch |err| switch (err) {
            error.EndOfStream => if (buf.items.len == 0) break,
            else => return err,
        };
        const trimmed = std.mem.trim(u8, buf.items, " \r\n\t");
        if (trimmed.len == 0) continue;

        var arena = std.heap.ArenaAllocator.init(allocator);
        defer arena.deinit();
        const a = arena.allocator();

        const parsed = std.json.parseFromSlice(Request, a, trimmed, .{ .ignore_unknown_fields = true }) catch {
            try stdout.writeAll("{\"status\":\"error\",\"type\":\"toast\",\"title\":\"Plugin Error\",\"body\":\"Invalid JSON\",\"is_error\":true}\n");
            continue;
        };
        const req = parsed.value;
        if (std.mem.eql(u8, req.op, "event")) {
            if (onEvent) |evFn| {
                const ev = try evFn(a, req);
                try std.json.stringify(ev, .{ .emit_null_optional_fields = false }, stdout);
                try stdout.writeByte('\n');
            } else {
                try stdout.writeAll("{\"type\":\"ok\"}\n");
            }
        } else {
            const view = try onSearch(a, req.query);
            const env = SearchEnvelope{
                .results = view.results,
                .nodes = view.nodes,
                .catalog = view.catalog,
                .@"error" = view.@"error",
                .toast = view.toast,
            };
            try std.json.stringify(env, .{ .emit_null_optional_fields = false }, stdout);
            try stdout.writeByte('\n');
        }
    }
}

test "comptime json serialization" {
    const env = SearchEnvelope{
        .catalog = .{ .layout = .strip, .selection_style = .zoom },
        .results = &.{.{ .id = "plugin:zig:1", .title = "Zig Item", .kind = "copy", .value = "ok" }},
    };
    var out = std.ArrayList(u8).init(std.testing.allocator);
    defer out.deinit();
    try std.json.stringify(env, .{ .emit_null_optional_fields = false }, out.writer());
    try std.testing.expect(std.mem.indexOf(u8, out.items, "\"layout\":\"strip\"") != null);
    try std.testing.expect(std.mem.indexOf(u8, out.items, "\"selection_style\":\"zoom\"") != null);
}
