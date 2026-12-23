/** How a push service has its tokens signed. */
export interface Signing {
  /** The algorithm as a JWT's header names it. */
  alg: string
  /** The key's algorithm, for importing it. */
  key: SubtleCryptoImportKeyAlgorithm
  /** The signature's. */
  signature: SubtleCryptoSignAlgorithm
}

/** A JWT of these claims, signed with a private key given as PKCS #8 in PEM. */
export async function signedJwt(signing: Signing, pem: string, header: object, claims: object): Promise<string> {
  const key = await crypto.subtle.importKey('pkcs8', pemBytes(pem), signing.key, false, ['sign'])
  const encoder = new TextEncoder()
  const part = (value: object): string => base64url(encoder.encode(JSON.stringify(value)))
  const said = `${part({ alg: signing.alg, ...header })}.${part(claims)}`
  const signature = await crypto.subtle.sign(signing.signature, key, encoder.encode(said))
  return `${said}.${base64url(new Uint8Array(signature))}`
}

function pemBytes(pem: string): Uint8Array {
  const base64 = pem.replace(/-----[A-Z ]+-----/g, '').replace(/\s+/g, '')
  return Uint8Array.from(atob(base64), (char) => char.charCodeAt(0))
}

function base64url(bytes: Uint8Array): string {
  return btoa(String.fromCharCode(...bytes))
    .replace(/\+/g, '-')
    .replace(/\//g, '_')
    .replace(/=+$/, '')
}
