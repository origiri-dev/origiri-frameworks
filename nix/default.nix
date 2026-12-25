{
  flake-parts,
  ...
}@inputs:
flake-parts.lib.mkFlake { inherit inputs; } {
  imports = [
    ./base.nix
  ];

  perSystem =
    { pkgs, craneLib, ... }:
    {
      # Broken on purpose: the lint reports what does not parse.
      treefmt.settings.formatter.slint.excludes = [
        "crates/origiri-hyohon-lint/tests/fixtures/lint/syntax/broken.slint"
      ];

      packages = rec {
        default = origiri-gallery;
        origiri-gallery = pkgs.callPackage ./pkgs/origiri-gallery.nix { inherit craneLib; };
      };
    };
}
