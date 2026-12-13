{
  description = "Ludus: ambiente di build (Rust da rust-toolchain.toml, Python con uv) dalle toolchain comuni di build-kit";

  inputs.build-kit.url = "github:GabryXnLab/build-kit";

  outputs = { self, build-kit }: {
    # chiaki-ng con la patch chiaki-tap (bridge/chiaki-tap): `nix build path:.#chiaki-tap` su ludus-pc.
    packages = build-kit.lib.eachSystem (system: {
      chiaki-tap = (build-kit.lib.pkgsFor system).callPackage ./bridge/chiaki-tap { };
    });
    # `nix develop` (a mano e in scripts/agent/remoto.sh): ludus-pc è NixOS senza rustup.
    devShells = build-kit.lib.eachSystem (system:
      let pkgs = build-kit.lib.pkgsFor system; in {
        default = (build-kit.lib.mkDevShell {
          inherit system;
          toolchain = ./rust-toolchain.toml;
          extraPackages = [ pkgs.uv pkgs.python312 pkgs.pkg-config pkgs.bubblewrap ];
        # Il Python che uv scarica cerca i certificati nei percorsi FHS, che su NixOS non esistono:
        # senza questo ogni HTTPS (DeepSeek, Jev) fallisce con CERTIFICATE_VERIFY_FAILED.
        # Nello shellHook perché `nix develop` non esporta SSL_CERT_FILE dato come attributo (misurato).
        }).overrideAttrs (old: {
          shellHook = (old.shellHook or "") + ''
            export SSL_CERT_FILE=${pkgs.cacert}/etc/ssl/certs/ca-bundle.crt
          '';
        });
      });
  };
}
