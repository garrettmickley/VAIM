%global debug_package %{nil}
Name:           vaim
Version:        %{vaim_version}
Release:        1%{?dist}
Summary:        Veilid Analog Instant Messenger
License:        MIT
ExclusiveArch:  x86_64
Source0:        vaim
Source1:        org.vaim.desktop
Source2:        LICENSE
Source3:        vaim.svg
# Windowing and graphics libraries that the GUI can load at runtime.
Requires:       libwayland-client libxkbcommon-x11 libX11 libXcursor libXi libXrandr
Requires:       libglvnd-glx libglvnd-egl
Requires:       /usr/bin/curl /usr/bin/pkexec

%description
A desktop instant messenger using the Veilid network.

%install
install -Dm755 %{SOURCE0} %{buildroot}%{_bindir}/vaim
install -Dm644 %{SOURCE1} %{buildroot}%{_datadir}/applications/org.vaim.desktop
install -Dm644 %{SOURCE2} %{buildroot}%{_licensedir}/vaim/LICENSE
install -Dm644 %{SOURCE3} %{buildroot}%{_datadir}/icons/hicolor/scalable/apps/org.vaim.svg

%files
%{_bindir}/vaim
%{_datadir}/applications/org.vaim.desktop
%{_datadir}/icons/hicolor/scalable/apps/org.vaim.svg
%license %{_licensedir}/vaim/
