export type Firmware = { efiType: string; preEnrolledKeys: boolean; microsoftCertificateMarker: string };

export function FirmwareInfo({ firmware }: { firmware?: Firmware | null }) {
  if (!firmware) return null;
  return <div className="firmware-info">
    <p>UEFI (OVMF) · EFI variables {firmware.efiType} · pre-enrolled keys {firmware.preEnrolledKeys ? "configured" : "not configured"} · Microsoft certificate marker {firmware.microsoftCertificateMarker}.</p>
    <p className="hint">The separate EFI variable volume is cloned onto the selected storage and included in deletion review. The primary disk size excludes it; planning allows another 16 MiB. Firmware and key enrollment settings are preserved. Guest boot and the actual Secure Boot state remain unverified.</p>
  </div>;
}
