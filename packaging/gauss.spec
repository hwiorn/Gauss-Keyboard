Name: gauss-keyboard
Version: %{gauss_version}
Release: 1
Summary: Gauss Keyboard for Linux
License: MIT
Source0: gauss-keyboard
Source1: LICENSE
%global debug_package %{nil}

%description
Gauss Keyboard for Linux.

%install
install -Dm755 %{SOURCE0} %{buildroot}%{_bindir}/gauss-keyboard
install -Dm644 %{SOURCE1} %{buildroot}%{_datadir}/licenses/%{name}/LICENSE

%files
%{_bindir}/gauss-keyboard
%license %{_datadir}/licenses/%{name}/LICENSE
