Name: gauss-keyboard
Version: %{gauss_version}
Release: 1
Summary: Gauss Keyboard for Linux
License: MIT
Source0: gauss-keyboard
Source1: LICENSE
Source3: THIRD_PARTY_NOTICES
Source2: io.github.hwiorn.GaussKeyboard.desktop
%if %{gauss_gui}
Requires: libwayland-client.so.0()(64bit)
Requires: libvulkan.so.1()(64bit)
Requires: libEGL.so.1()(64bit)
%endif
%global debug_package %{nil}

%description
Gauss Keyboard for Linux.

%install
install -Dm644 %{SOURCE3} %{buildroot}%{_datadir}/licenses/%{name}/THIRD_PARTY_NOTICES
install -Dm755 %{SOURCE0} %{buildroot}%{_bindir}/gauss-keyboard
install -Dm644 %{SOURCE1} %{buildroot}%{_datadir}/licenses/%{name}/LICENSE

%if %{gauss_gui}
install -Dm644 %{SOURCE2} %{buildroot}%{_datadir}/applications/io.github.hwiorn.GaussKeyboard.desktop
%endif

%files
%if %{gauss_gui}
%{_datadir}/applications/io.github.hwiorn.GaussKeyboard.desktop
%endif
%{_bindir}/gauss-keyboard
%license %{_datadir}/licenses/%{name}/LICENSE
%license %{_datadir}/licenses/%{name}/THIRD_PARTY_NOTICES
