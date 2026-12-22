{
  description = "Finsh — cross-platform native Jellyfin client built on NSH and Rust";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
  };

  outputs = { self, nixpkgs }:
    let
      systems = [ "x86_64-linux" "aarch64-linux" "aarch64-darwin" "x86_64-darwin" ];
      forAllSystems = f: nixpkgs.lib.genAttrs systems (system: f nixpkgs.legacyPackages.${system});

      nshVersion = "0.10.1";
      nshSources = {
        x86_64-linux = {
          asset = "nsh-linux-x86_64.tar.gz";
          sha256 = "2db39dbf996459f477d34d7ab95e730ec4af1902965fd0b6cb9ea34bc1a18ed6";
        };
        aarch64-linux = {
          asset = "nsh-linux-arm64.tar.gz";
          sha256 = "5930aa77a4ad1d809f06dabf4dafd65f474e6ac0e751d51923c14e68a4e3acbf";
        };
        aarch64-darwin = {
          asset = "nsh-macos-arm64.tar.gz";
          sha256 = "cc5d47a2b914517ccf87d1077562daf8c4f1849ae2bd5a885290642f1aa50678";
        };
        x86_64-darwin = {
          asset = "nsh-macos-x86_64.tar.gz";
          sha256 = "c30785be36c32b79ab788fd0aa60a2b316a4bb188a43daf3311490b36f7835e3";
        };
      };

      finshVersion = "0.2.1";
      finshSources = {
        x86_64-linux = {
          asset = "finsh-${finshVersion}-linux-x86_64.tar.gz";
          sha256 = "b08ee2bc657d785e84d218b168b6244957fb3af7a390ec47a21531386a336283";
        };
      };

      mkLinuxRuntimeLibs = pkgs: with pkgs; [
        stdenv.cc.cc.lib
        zlib
        openssl
        gtk4
        libadwaita
        glib
        cairo
        pango
        gdk-pixbuf
        graphene
        gst_all_1.gstreamer
        gst_all_1.gst-plugins-base
        gst_all_1.gst-plugins-good
        gst_all_1.gst-plugins-bad
        gst_all_1.gst-plugins-ugly
        gst_all_1.gst-libav
        libGL
        vulkan-loader
        wayland
        libxkbcommon
      ];

      mkFinsh = pkgs:
        let
          srcInfo = finshSources.${pkgs.stdenv.hostPlatform.system};
          gstPluginPath = pkgs.lib.makeSearchPathOutput "lib" "lib/gstreamer-1.0" ([
            pkgs.pipewire
          ] ++ (with pkgs.gst_all_1; [
            gstreamer
            gst-plugins-base
            gst-plugins-good
            gst-plugins-bad
            gst-plugins-ugly
            gst-libav
          ]));
        in
        pkgs.stdenv.mkDerivation {
          pname = "finsh";
          version = finshVersion;

          src = pkgs.fetchurl {
            url = "https://github.com/flyewic/finsh/releases/download/v${finshVersion}/${srcInfo.asset}";
            sha256 = srcInfo.sha256;
          };

          nativeBuildInputs = [
            pkgs.autoPatchelfHook
            pkgs.wrapGAppsHook4
            pkgs.makeWrapper
          ];
          buildInputs = (mkLinuxRuntimeLibs pkgs) ++ [
            pkgs.glib-networking
          ];

          dontBuild = true;
          dontStrip = true;
          dontWrapGApps = true;

          installPhase = ''
            runHook preInstall
            mkdir -p \
              "$out/lib/finsh" \
              "$out/bin" \
              "$out/share/applications" \
              "$out/share/icons/hicolor/256x256/apps" \
              "$out/share/icons/hicolor/scalable/apps" \
              "$out/share/metainfo"

            cp -a . "$out/lib/finsh/"
            chmod +x "$out/lib/finsh/Finsh"

            if [ -f "$out/lib/finsh/dev.finsh.app.png" ]; then
              cp "$out/lib/finsh/dev.finsh.app.png" "$out/share/icons/hicolor/256x256/apps/dev.finsh.app.png"
            fi
            cp ${./assets/icon/rounded.svg} "$out/share/icons/hicolor/scalable/apps/dev.finsh.app.svg"
            if [ -f "$out/lib/finsh/dev.finsh.app.metainfo.xml" ]; then
              cp "$out/lib/finsh/dev.finsh.app.metainfo.xml" "$out/share/metainfo/dev.finsh.app.metainfo.xml"
            fi

            cat > "$out/share/applications/dev.finsh.app.desktop" <<EOF
            [Desktop Entry]
            Type=Application
            Name=Finsh
            GenericName=Media Player
            Comment=Native Jellyfin media client
            Exec=finsh %U
            Icon=dev.finsh.app
            StartupWMClass=dev.finsh.app
            Terminal=false
            Categories=AudioVideo;Video;Player;TV;
            Keywords=jellyfin;media;video;movies;shows;music;
            EOF

            runHook postInstall
          '';

          preFixup = ''
            makeWrapper "$out/lib/finsh/Finsh" "$out/bin/finsh" \
              "''${gappsWrapperArgs[@]}" \
              --prefix GIO_EXTRA_MODULES : "${pkgs.glib-networking}/lib/gio/modules" \
              --prefix GST_PLUGIN_SYSTEM_PATH_1_0 : "${gstPluginPath}" \
              --prefix PATH : "${pkgs.lib.makeBinPath [ pkgs.mpv ]}"
          '';

          meta = with pkgs.lib; {
            description = "Cross-platform native Jellyfin client built on NSH and Rust";
            homepage = "https://github.com/flyewic/finsh";
            license = licenses.asl20;
            platforms = [ "x86_64-linux" ];
            mainProgram = "finsh";
          };
        };

      mkNsh = pkgs:
        let
          srcInfo = nshSources.${pkgs.stdenv.hostPlatform.system};
          linuxRuntimeLibs = mkLinuxRuntimeLibs pkgs;
        in
        pkgs.stdenv.mkDerivation {
          pname = "nsh";
          version = nshVersion;

          src = pkgs.fetchurl {
            url = "https://github.com/longbridge/nsh/releases/download/v${nshVersion}/${srcInfo.asset}";
            sha256 = srcInfo.sha256;
          };

          nativeBuildInputs = pkgs.lib.optionals pkgs.stdenv.hostPlatform.isLinux [ pkgs.autoPatchelfHook ];
          buildInputs = pkgs.lib.optionals pkgs.stdenv.hostPlatform.isLinux linuxRuntimeLibs;
          # Static archive objects inside nsh-linux-app.link are not runtime binaries.
          autoPatchelfIgnoreMissingDeps = [ ];

          dontBuild = true;
          dontStrip = true;

          installPhase = ''
            runHook preInstall
            mkdir -p "$out/lib/nsh" "$out/bin"
            cp -a . "$out/lib/nsh/"
            chmod +x "$out/lib/nsh/bin/nsh"
            ln -s "$out/lib/nsh/bin/nsh" "$out/bin/nsh"
            runHook postInstall
          '';
        };
    in
    {
      packages = forAllSystems (pkgs:
        let
          hasFinsh = builtins.hasAttr pkgs.stdenv.hostPlatform.system finshSources;
        in
        {
          nsh = mkNsh pkgs;
        } // pkgs.lib.optionalAttrs hasFinsh {
          finsh = mkFinsh pkgs;
          default = mkFinsh pkgs;
        });

      devShells = forAllSystems (pkgs:
        let
          nsh = mkNsh pkgs;
        in
        {
          default = pkgs.mkShell {
            packages = with pkgs; [
              nsh
              cargo
              rustc
              rustfmt
              clippy
              pkg-config
              ffmpeg
              mpv
              openssl
            ] ++ pkgs.lib.optionals pkgs.stdenv.hostPlatform.isLinux [
              gtk4
              libadwaita
              glib-networking
              harfbuzz
              fontconfig
              vulkan-loader
              pipewire
              gst_all_1.gstreamer
              gst_all_1.gst-plugins-base
              gst_all_1.gst-plugins-good
              gst_all_1.gst-plugins-bad
              gst_all_1.gst-plugins-ugly
              gst_all_1.gst-libav
            ];

            shellHook = pkgs.lib.optionalString pkgs.stdenv.hostPlatform.isLinux ''
              export GIO_EXTRA_MODULES="${pkgs.glib-networking}/lib/gio/modules''${GIO_EXTRA_MODULES:+:$GIO_EXTRA_MODULES}"
              export GST_PLUGIN_SYSTEM_PATH_1_0="${pkgs.lib.makeSearchPathOutput "lib" "lib/gstreamer-1.0" ([
                pkgs.pipewire
              ] ++ (with pkgs.gst_all_1; [
                gstreamer
                gst-plugins-base
                gst-plugins-good
                gst-plugins-bad
                gst-plugins-ugly
                gst-libav
              ]))}"
            '';
          };
        });
    };
}
