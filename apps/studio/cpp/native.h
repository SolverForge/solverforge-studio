#pragma once

// Qt application APIs that cxx-qt-lib does not wrap. Rust decides what is
// applied; this file only talks to Qt.

#include <QtCore/QString>
#include <QtCore/QStringList>

namespace studio {

void configure_renderer();

// Registers the faces compiled into the binary. Returns how many failed.
int register_bundled_fonts();

// Makes `family` the application-wide default face.
void apply_application_font(const QString& family);

// Families installed on this system, plus the bundled ones.
QStringList font_families();

// Makes the module at `uri` the Qt Quick Controls style. Must run before the
// first QML engine exists.
void apply_controls_style(const QString& uri);

// Sets the icon every window and the task bar use.
void set_application_icon();
bool save_clipboard_image(const QString& path);
void copy_text(const QString& text);
// Shows a local folder in the file manager.
bool open_folder(const QString& path);

} // namespace studio
