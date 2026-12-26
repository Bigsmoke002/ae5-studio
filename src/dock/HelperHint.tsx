/** Fehlt nur, wenn die App aus dem Quellordner laeuft statt aus dem Paket. */
export function HelperHint({ what }: { what: string }) {
  return <p className="dim note">{what} Er wird mit dem Paket installiert, hier läuft die App ohne.</p>;
}
