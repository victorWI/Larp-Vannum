Play counts of the profile build (scripts/PGO.md), `<fingerprint>-<file>.profraw`. The release build
merges those whose fingerprint (rustc and Cargo.lock) matches its own and optimises for them. They
hold counters and function names of vodka.exe only, no paths or user data.
