# Windows installer

Placeholder for the Inno Setup 6 script (`liora.iss`), the optional program-scoped
Private-profile firewall rule, and shell integration ("Send with Liora" context menu)
per doc 12 §6.2. Produced artifact: `Liora-Setup-<version>-x64.exe` (Authenticode-signed,
RFC 3161 timestamped; verified with `signtool verify /pa /all`).

The script is added in Phase 4 together with the signed `Liora.exe` staging step.
No file association is required in v1.0 (offers use QR/code).
