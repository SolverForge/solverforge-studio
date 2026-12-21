TEMPLATE = lib
CONFIG += plugin c++17 release
CONFIG -= debug_and_release
QT += quick testlib
TARGET = studio_keys
DESTDIR = generic
DEFINES += STUDIO_KEYS_PLUGIN
SOURCES += catalog_keys_test.cpp schedule_test.cpp volume_test.cpp
