# ConductorBird and ChoirBird in the Microsoft Store (COND-24, DESK-01)

ConductorBird for Windows ships in the Microsoft Store as an MSIX bundle
(x64 and Arm64). The Store signs the package, so we buy no code signing
certificate and users see no SmartScreen warning. Plans are still bought
with Stripe in the browser: Store policy 10.8.1 lets a non-game PC app use
its own payment, and Microsoft takes no share of it.

## Identity (Partner Center > ConductorBird > Product identity)

| Field | Value |
|---|---|
| Package/Identity/Name | `HansKstelHrd.ConductorBird` |
| Package/Identity/Publisher | `CN=089E6FE2-A728-4499-AA57-1C2585F2247A` |
| PublisherDisplayName | Hans Kästel Hård |
| Package family name | `HansKstelHrd.ConductorBird_9r650mh13pdhy` |
| Store ID | `9NSSPNNBM9WR` |

None of these are secret. They are the defaults in `tools/msix/pack.ps1`
and `tools/msix/bundle.ps1`; the package must match them exactly.

## How the package is built

- `app/src-tauri/msix/<edition>/AppxManifest.xml`: the manifest template
  of `conductor` or `choir`, and `msix/<edition>/Assets/` its logos (made
  from `icons-conductor/icon.png` and `icons/`).
- `.github/workflows/windows.yml`: each installer job also packs its exe
  (`tools/msix/pack.ps1`), and the `msix-bundle` job joins them
  (`tools/msix/bundle.ps1`). The artifact `ConductorBird-msix` holds:
  - `ConductorBird.msixbundle`: unsigned; **upload this** to Partner Center.
  - `ConductorBird-test-signed.msixbundle` and `ConductorBird-test.cer`: for
    installing by hand on a test PC (below). Never upload these.
- Version: `tauri.conf.json`'s version with a revision of 0 (1.2.7 gives
  1.2.7.0), the same number as on iPad, Mac and Android (NFR-14). Every
  Store submission needs a higher version than the last, so bump
  `tauri.conf.json` (and tag) before packing a new submission. (Up to
  0.1.100.0 the third part was the CI run number.)
- The Store app's data is in the package's own folder (write virtualization
  on, the Windows default; no `unvirtualizedResources`), and Windows removes
  it when the app is uninstalled. Microsoft refused the capability on
  2026-12-31 (10.6.3) because the register holds choir members' personal
  data. The NSIS installer's app still uses the real
  `%APPDATA%\se.nikielhard.conductorbird`; a conductor moves between the two
  with a backup file or the synced library folder. The help text warns
  about the uninstall. ChoirBird still has the capability (approved).
- Private scores in `app/src-tauri/resources/scores` are never packed.

## Test install on a Windows PC or VM

In an administrator PowerShell, once per certificate (each CI run makes a
new one):

```powershell
Import-Certificate -FilePath ConductorBird-test.cer -CertStoreLocation Cert:\LocalMachine\TrustedPeople
Add-AppxPackage ConductorBird-test-signed.msixbundle
```

Remove with `Get-AppxPackage HansKstelHrd.ConductorBird | Remove-AppxPackage`.

## Submission in Partner Center

1. Pricing and availability: **Free**. The subscription is sold outside the
   Store; say so in the description and the certification notes.
2. Properties: category Music; the app needs internet for sign-in, choirs
   and purchase, and works offline otherwise.
3. Age ratings: the questionnaire (no user-to-user content shown publicly;
   it handles personal data of choir members).
4. Packages: upload `ConductorBird.msixbundle`.
5. Restricted capabilities, explain in "Submission options > Notes for
   certification":
   - `runFullTrust`: a desktop (Win32) app built with Tauri. It is the
     only restricted capability; say that `unvirtualizedResources` is
     withdrawn (the text is in the listing file).
6. Store listing in Swedish and English: the texts, certification notes
   and screenshots are in `docs/store/microsoft-store-listing.md`. Privacy
   policy `https://nikielhard.se/en/conductorbird/privacy` (live since
   2026-12-13, with `/se/`); it covers the account email, the Stripe plan
   and the member register kept on the conductor's computers.
7. Submit. Certification usually takes a few days.

Listings go in fastest through Store listings > Export listings, then
`python3 tools/store/ms_listing.py choir|conductor <exported.csv>
<shots dir> <out dir>`, then Import listings > Upload folder with `<out dir>`.

Status 2026-12-13:

- ChoirBird: submission 1152921505702693567 **submitted for
  certification** (all sections complete, en-us and sv-se listings).
- ConductorBird: submission 1152921505702693850 **submitted for
  certification** with package 0.1.100.0 (x64 + arm64, CI run 49111308676,
  commit eac50e2, which shows ConductorBird's own name and mark). Pricing
  free, properties (Music + Education, privacy URL, website, support,
  "purchases outside the Store" declared), IARC rating, restricted
  capability justifications, certification notes and en-us/sv-se listings
  all complete. Stripe is in live mode (`docs/stripe.md`).
- ConductorBird, 2026-12-22: certification failed. 10.1.5: the description
  sent singers to ChoirBird on other platforms (software outside the
  Store). 10.6.3: the restricted capability request was put on hold until
  that is fixed, not refused. The listing texts now name ChoirBird only as
  a Microsoft Store app (it is listed there); paste them and resubmit with
  the capability request kept.
- ConductorBird, 2026-12-31: certification failed again, 10.6.3 only: the
  request for `unvirtualizedResources` was denied (personal data left
  behind after an uninstall; no answers on what was virtualized). Decision
  by the product owner the same day: remove the capability. Resubmit with
  the new package and the new certification notes.
- ConductorBird, 2027-01-01: **published in the Microsoft Store** (package
  1.2.12.0 without `unvirtualizedResources`, CI run 52947590121, commit
  `97e2bb1`; reported by the product owner).
- ChoirBird, 2026-12-31: the product owner uploaded package 1.2.12.0
  (x64 + arm64, CI run 52404077998, tag `v1.2.12`) in Partner Center and
  sent it in. **Waiting for Microsoft's certification.**
- Tip: if Packages stays on "Analyzing package" for many minutes, reload
  the page. The upload was already done and Save became active.

## ChoirBird (DESK-01)

ChoirBird for Windows is free and ships the same way as its own Store
product, beside ConductorBird. The same CI jobs build it after
ConductorBird (`pack.ps1 -Edition choir`, `bundle.ps1 -Edition choir`);
the artifacts are `ChoirBird-windows-installer`,
`ChoirBird-windows-arm64-installer` and `ChoirBird-msix`
(`ChoirBird.msixbundle`, `ChoirBird-test-signed.msixbundle`,
`ChoirBird-test.cer`). Its library stays in the real
`%APPDATA%\se.nikielhard.choirbird`, and it declares `choirbird://`, so
the join page's "Open in ChoirBird" reaches it.

Identity (Partner Center > ChoirBird > Product identity, reserved
2026-12-12; the defaults `pack.ps1 -Edition choir` uses):

| Field | Value |
|---|---|
| Package/Identity/Name | `HansKstelHrd.ChoirBird` |
| Package/Identity/Publisher | `CN=089E6FE2-A728-4499-AA57-1C2585F2247A` |
| PublisherDisplayName | Hans Kästel Hård |
| Package family name | `HansKstelHrd.ChoirBird_9r650mh13pdhy` |
| Store ID | `9NVN3WZWJFBQ` |

The package CI built (`ChoirBird-msix`, run 49031910206) installed in the
test VM with exactly this family name. Upload `ChoirBird.msixbundle`.

Listing: category Music, **Free**, no in-app purchase. Notes for
certification: `runFullTrust` (Tauri desktop app) and
`unvirtualizedResources` (the singer's library in `%APPDATA%`, shared with
the installer's app, kept on uninstall). Privacy policy: ChoirBird's
existing page (updated 2026-12-13: nothing is collected unless the singer
joins a choir; then name, part, device name, device key, address and push
token, and scores go device to device).

## Not covered

- WebView2: Windows 11 has it; Windows 10 has had it through Windows Update
  since 2021. A PC without it shows an error at start.
- The direct-download NSIS installer is still unsigned and still meets
  SmartScreen.
