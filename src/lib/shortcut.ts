export const isMac = /Mac/.test(navigator.platform)
export function chord(e: KeyboardEvent) {
  return [
    (e.ctrlKey && !isMac) || (e.metaKey && isMac)
      ? 'CommandOrControl'
      : e.ctrlKey
        ? 'Control'
        : e.metaKey
          ? 'Super'
          : '',
    e.altKey ? 'Alt' : '',
    e.shiftKey ? 'Shift' : '',
    e.code.replace(/^(Key|Digit)/, ''),
  ]
    .filter(Boolean)
    .join('+')
}
