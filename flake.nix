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

      mkNsh = pkgs:
        let
          srcInfo = nshSources.${pkgs.stdenv.hostPlatform.system};
          linuxRuntimeLibs = with pkgs; [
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
      packages = forAllSystems (pkgs: {
        nsh = mkNsh pkgs;
      });

      devShells = forAllSystems (pkgs:
        let
          nsh = mkNsh pkgs;
        in
        {
          default = pkgs.mkShell {
            packages = with pkgs; [
              nsh
              pkg-config
              ffmpeg
              mpv
              openssl
            ] ++ pkgs.lib.optionals pkgs.stdenv.hostPlatform.isLinux [
              gtk4
              libadwaita
              glib-networking
              gst_all_1.gstreamer
              gst_all_1.gst-plugins-base
              gst_all_1.gst-plugins-good
              gst_all_1.gst-plugins-bad
              gst_all_1.gst-plugins-ugly
              gst_all_1.gst-libav
            ];

            shellHook = pkgs.lib.optionalString pkgs.stdenv.hostPlatform.isLinux ''
              export GIO_EXTRA_MODULES="${pkgs.glib-networking}/lib/gio/modules''${GIO_EXTRA_MODULES:+:$GIO_EXTRA_MODULES}"
              export GST_PLUGIN_SYSTEM_PATH_1_0="${pkgs.lib.makeSearchPathOutput "lib" "lib/gstreamer-1.0" (with pkgs.gst_all_1; [
                gstreamer
                gst-plugins-base
                gst-plugins-good
                gst-plugins-bad
                gst-plugins-ugly
                gst-libav
              ])}"
            '';
          };
        });
    };
}
