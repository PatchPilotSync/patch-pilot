Where a Windows plug-in's vendor comes from when `CompanyName` isn't simply
there. PE files are resource-only stubs from `fixtures/tools/make-pe-stub.sh`
(no code); vendors are made up.

| File | Covers |
|---|---|
| `Acme Editor.dll` | Declares a UTF-8 translation (65001) but writes its strings in a 04B0 table, like Soundtower's editors: the strings are still read |
| `Acme Suite.dll` | No `CompanyName`; the vendor comes from `LegalCopyright` ("Acme Multimedia 2008-2023"), like IK Multimedia's T-RackS 5 |
| `Acme Wrapped.vst3` | A PACE copy-protection wrapper's resource: neither its name nor PACE is taken for the plug-in |
