Name: gauss-keyboard
Version: %{gauss_version}
Release: 1
Summary: Gauss Keyboard for Linux
License: MIT AND Apache-2.0 AND BSD-2-Clause AND Unicode-3.0 AND CC0-1.0 AND CC-BY-2.0-FR AND LicenseRef-IPADIC
Source7: LEXICON_NOTICES
Source0: gauss-keyboard
Source1: LICENSE
Source6: gauss-kde
Source3: THIRD_PARTY_NOTICES
Source4: LICENSE-APACHE
Source5: NOTICE-GAUSS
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
install -Dm644 %{SOURCE7} %{buildroot}%{_datadir}/licenses/%{name}/LEXICON_NOTICES
install -Dm644 %{SOURCE3} %{buildroot}%{_datadir}/licenses/%{name}/THIRD_PARTY_NOTICES
install -Dm755 %{SOURCE0} %{buildroot}%{_bindir}/gauss-keyboard
install -Dm644 %{SOURCE1} %{buildroot}%{_datadir}/licenses/%{name}/LICENSE

%if %{gauss_gui}
install -Dm755 %{SOURCE6} %{buildroot}%{_bindir}/gauss-kde
install -Dm644 %{SOURCE2} %{buildroot}%{_datadir}/applications/io.github.hwiorn.GaussKeyboard.desktop
%endif

install -m644 %{SOURCE4} %{SOURCE5} %{buildroot}%{_datadir}/licenses/%{name}/

%files
%if %{gauss_gui}
%{_datadir}/applications/io.github.hwiorn.GaussKeyboard.desktop
%{_bindir}/gauss-kde
%endif
%{_bindir}/gauss-keyboard
%license %{_datadir}/licenses/%{name}/LICENSE
%license %{_datadir}/licenses/%{name}/LEXICON_NOTICES
%license %{_datadir}/licenses/%{name}/THIRD_PARTY_NOTICES
%license %{_datadir}/licenses/%{name}/LICENSE-APACHE
%license %{_datadir}/licenses/%{name}/NOTICE-GAUSS
