%global debug_package %{nil}

Name:           drawcraft
Version:        0.1.0
Release:        3%{?dist}
Summary:        Pure-Rust DrawCraft whiteboard and diagramming application
License:        MIT
BuildArch:      x86_64
Requires:       hicolor-icon-theme
Obsoletes:      excalidraw-rust <= 0.1.0

%description
DrawCraft is a pure-Rust desktop whiteboard and diagramming application powered
by tiny-skia rendering, procedural hand-drawn geometry, full `.drawcraft` and
legacy `.excalidraw` scene compatibility, a headless CLI (`drawcraft-cli`), and
an embedded Model Context Protocol (MCP) server.

%install
rm -rf %{buildroot}
install -Dm755 "%{getenv:DRAWCRAFT_BIN}" "%{buildroot}%{_bindir}/drawcraft"
install -Dm755 "%{getenv:DRAWCRAFT_CLI_BIN}" "%{buildroot}%{_bindir}/drawcraft-cli"
install -Dm644 "%{getenv:DRAWCRAFT_ROOT}/packaging/drawcraft.desktop" "%{buildroot}%{_datadir}/applications/drawcraft.desktop"
install -Dm644 "%{getenv:DRAWCRAFT_ROOT}/packaging/drawcraft.xml" "%{buildroot}%{_datadir}/mime/packages/drawcraft.xml"
install -Dm644 "%{getenv:DRAWCRAFT_ASSETS}/app_icon_48.png" "%{buildroot}%{_datadir}/icons/hicolor/48x48/apps/drawcraft.png"
install -Dm644 "%{getenv:DRAWCRAFT_ASSETS}/app_icon_128.png" "%{buildroot}%{_datadir}/icons/hicolor/128x128/apps/drawcraft.png"
install -Dm644 "%{getenv:DRAWCRAFT_ASSETS}/app_icon_256.png" "%{buildroot}%{_datadir}/icons/hicolor/256x256/apps/drawcraft.png"
install -Dm644 "%{getenv:DRAWCRAFT_ASSETS}/app_icon_512.png" "%{buildroot}%{_datadir}/icons/hicolor/512x512/apps/drawcraft.png"
install -Dm644 "%{getenv:DRAWCRAFT_ASSETS}/app_icon.svg" "%{buildroot}%{_datadir}/icons/hicolor/scalable/apps/drawcraft.svg"
install -Dm644 "%{getenv:DRAWCRAFT_ROOT}/LICENSE" "%{buildroot}%{_licensedir}/%{name}/LICENSE"
install -Dm644 "%{getenv:DRAWCRAFT_ROOT}/README.md" "%{buildroot}%{_docdir}/%{name}/README.md"
install -Dm644 "%{getenv:DRAWCRAFT_ROOT}/THIRD_PARTY_NOTICES" "%{buildroot}%{_docdir}/%{name}/THIRD_PARTY_NOTICES"
install -Dm644 "%{getenv:DRAWCRAFT_ROOT}/ATTRIBUTION.md" "%{buildroot}%{_docdir}/%{name}/ATTRIBUTION.md"

%post
if [ -x /usr/bin/gtk-update-icon-cache ]; then
    /usr/bin/gtk-update-icon-cache -q -f -t /usr/share/icons/hicolor || :
fi
if [ -x /usr/bin/update-desktop-database ]; then
    /usr/bin/update-desktop-database -q /usr/share/applications || :
fi
if [ -x /usr/bin/update-mime-database ]; then
    /usr/bin/update-mime-database /usr/share/mime || :
fi

%postun
if [ -x /usr/bin/gtk-update-icon-cache ]; then
    /usr/bin/gtk-update-icon-cache -q -f -t /usr/share/icons/hicolor || :
fi
if [ -x /usr/bin/update-desktop-database ]; then
    /usr/bin/update-desktop-database -q /usr/share/applications || :
fi
if [ -x /usr/bin/update-mime-database ]; then
    /usr/bin/update-mime-database /usr/share/mime || :
fi

%files
%{_bindir}/drawcraft
%{_bindir}/drawcraft-cli
%{_datadir}/applications/drawcraft.desktop
%{_datadir}/mime/packages/drawcraft.xml
%{_datadir}/icons/hicolor/48x48/apps/drawcraft.png
%{_datadir}/icons/hicolor/128x128/apps/drawcraft.png
%{_datadir}/icons/hicolor/256x256/apps/drawcraft.png
%{_datadir}/icons/hicolor/512x512/apps/drawcraft.png
%{_datadir}/icons/hicolor/scalable/apps/drawcraft.svg
%license %{_licensedir}/%{name}/LICENSE
%doc %{_docdir}/%{name}/README.md
%doc %{_docdir}/%{name}/THIRD_PARTY_NOTICES
%doc %{_docdir}/%{name}/ATTRIBUTION.md

%changelog
* Sun Dec 06 2026 DrawCraft <dev@drawcraft.local> - 0.1.0-3
- Add panic-free workspace lints, engine/UI unwind guards, GPU fallback sentinel, and persistent crash logging

* Sat Dec 05 2026 DrawCraft <dev@drawcraft.local> - 0.1.0-2
- Bundle drawcraft-cli with headless engine, MCP server, and --control protocol support

* Fri Dec 04 2026 DrawCraft <dev@drawcraft.local> - 0.1.0-1
- Rename application to DrawCraft, add .drawcraft file format & MIME association, larger scaled UI, full color popover, and refined window controls
