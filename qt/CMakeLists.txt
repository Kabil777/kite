cmake_minimum_required(VERSION 3.21)
project(kite_shell_qt LANGUAGES C CXX)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_AUTOMOC ON)

find_package(Qt6 6.5 REQUIRED COMPONENTS Core Gui Widgets WaylandClient WaylandScannerTools)
find_package(Qt6WaylandClientPrivate REQUIRED)

if(NOT TARGET Wayland::Scanner)
    find_program(WAYLAND_SCANNER_EXE wayland-scanner REQUIRED)
    add_executable(Wayland::Scanner IMPORTED)
    set_target_properties(Wayland::Scanner PROPERTIES IMPORTED_LOCATION "${WAYLAND_SCANNER_EXE}")
endif()

find_library(WAYLAND_CLIENT_LIB wayland-client REQUIRED)
find_library(SQLITE3_LIB sqlite3 REQUIRED)

set(KITE_RUST_STATICLIB "${CMAKE_CURRENT_SOURCE_DIR}/../target/release/libkite_shell.a"
    CACHE FILEPATH "Path to libkite_shell.a")

add_library(kite-layer-shell MODULE
    shell_plugin/layer_shell_plugin.h
    shell_plugin/layer_shell_plugin.cpp
)
qt6_generate_wayland_protocol_client_sources(kite-layer-shell
    PRIVATE_CODE
    FILES
        "${CMAKE_CURRENT_SOURCE_DIR}/protocols/wlr-layer-shell-unstable-v1.xml"
        "/usr/share/wayland-protocols/stable/xdg-shell/xdg-shell.xml"
)
target_include_directories(kite-layer-shell PRIVATE
    "${CMAKE_CURRENT_BINARY_DIR}"
    "${CMAKE_CURRENT_SOURCE_DIR}/shell_plugin"
)
target_link_libraries(kite-layer-shell PRIVATE
    Qt6::Core
    Qt6::Gui
    Qt6::WaylandClient
    Qt6::WaylandClientPrivate
    ${WAYLAND_CLIENT_LIB}
)
set_target_properties(kite-layer-shell PROPERTIES
    LIBRARY_OUTPUT_DIRECTORY "${CMAKE_CURRENT_BINARY_DIR}/plugins/wayland-shell-integration"
    PREFIX "lib"
    OUTPUT_NAME "kite-layer-shell"
)

add_executable(kite-shell-qt
    src/main.cpp
    src/blur_helper.h
    src/blur_helper.cpp
    src/search_bar.h
    src/search_bar.cpp
    src/result_model.h
    src/result_model.cpp
    src/result_delegate.h
    src/result_delegate.cpp
    src/footer_bar.h
    src/footer_bar.cpp
    src/action_palette.h
    src/action_palette.cpp
    src/filter_menu.h
    src/filter_menu.cpp
    src/detail_panel.h
    src/detail_panel.cpp
    src/markdown_doc.h
    src/markdown_doc.cpp
    src/markdown_view.h
    src/markdown_view.cpp
    src/marketplace_panel.h
    src/marketplace_panel.cpp
    src/popup_overlay.h
    src/popup_overlay.cpp
    src/node_view.h
    src/node_view.cpp
    src/launcher_window.h
    src/launcher_window.cpp
    src/kite_core.h
    src/kite_theme.h
    src/kite_models.h
)
qt6_generate_wayland_protocol_client_sources(kite-shell-qt
    PRIVATE_CODE
    FILES "/usr/share/wayland-protocols/staging/ext-background-effect/ext-background-effect-v1.xml"
)
target_include_directories(kite-shell-qt PRIVATE
    "${CMAKE_CURRENT_BINARY_DIR}"
    "${CMAKE_CURRENT_SOURCE_DIR}/src"
)
target_link_libraries(kite-shell-qt PRIVATE
    Qt6::Core
    Qt6::Gui
    Qt6::Widgets
    Qt6::WaylandClient
    Qt6::WaylandClientPrivate
    "${KITE_RUST_STATICLIB}"
    ${WAYLAND_CLIENT_LIB}
    ${SQLITE3_LIB}
    pthread
    dl
    m
)
