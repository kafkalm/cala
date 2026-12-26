// Incoming clients have no Core to query. Match the names sent during pairing,
// including the original iOS client's fixed name.
export function mobileDevice(name: string) {
  switch (name.trim().toLowerCase().replace(/^cala\s+/, '')) {
    case 'iphone': return 'phone';
    case 'iphone duo': return 'duo';
    case 'ipad': return 'ipad';
    case 'android': case 'android phone': return 'android';
  }
}
