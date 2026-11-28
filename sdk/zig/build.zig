const std = @import("std");

pub fn build(b: *std.Build) void {
    const target = b.standardTargetOptions(.{});
    const optimize = b.standardOptimizeOption(.{});

    _ = b.addModule("kite", .{
        .root_source_file = b.path("src/kite.zig"),
    });

    const tests = b.addTest(.{
        .root_source_file = b.path("src/kite.zig"),
        .target = target,
        .optimize = optimize,
    });
    const run_tests = b.addRunArtifact(tests);
    const test_step = b.step("test", "Run KITE Zig SDK tests");
    test_step.dependOn(&run_tests.step);
}
