# Package the same tested static executable as the Debian archive.
%global debug_package %{nil}
%global __brp_strip %{nil}
%global __brp_strip_comment_note %{nil}
%global __brp_strip_lto %{nil}

Name: ydodesk
Version: %{ydodesk_version}
Release: 1
Summary: Linux desktop automation CLI and local MCP server
License: LicenseRef-Unspecified
ExclusiveArch: x86_64
Source0: ydodesk
Source1: README.md

%description
Inspect desktop metadata, query accessible controls and perform explicitly
authorized desktop actions using native Linux interfaces.

%install
install -Dm755 %{SOURCE0} %{buildroot}%{_bindir}/ydodesk
install -Dm644 %{SOURCE1} %{buildroot}%{_docdir}/ydodesk/README.md

%files
%{_bindir}/ydodesk
%{_docdir}/ydodesk
