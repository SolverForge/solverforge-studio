cmake_minimum_required(VERSION 3.24)
project(StudioWeb LANGUAGES CXX)
find_package(Qt6 6.11.3 EXACT REQUIRED COMPONENTS Quick QuickControls2 Svg)
qt_standard_project_setup()

# Keep the CXX-Qt registration objects, even when only QML references them.
qt_add_executable(instruments ../cpp/web.cpp)
qt_add_resources(instruments "instruments" PREFIX / FILES Instruments.qml)
target_link_libraries(instruments PRIVATE
    -Wl,--whole-archive "${STUDIO_ARCHIVE}" -Wl,--no-whole-archive
    Qt6::Quick Qt6::QuickControls2 Qt6::Svg)
set(storage "${CMAKE_CURRENT_SOURCE_DIR}/storage.js")
set_property(TARGET instruments APPEND PROPERTY LINK_DEPENDS "${storage}")
target_link_options(instruments PRIVATE -lidbfs.js "SHELL:--pre-js ${storage}")
qt_import_qml_plugins(instruments)
