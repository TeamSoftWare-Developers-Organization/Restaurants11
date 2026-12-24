/**
 * التحقق مما إذا كان التطبيق يعمل داخل بيئة سطح المكتب (Tauri أو Electron أو pywebview).
 */
export function isDesktopRuntime(): boolean {
    if (typeof window === 'undefined') {
        return false;
    }

    const protocol = window.location.protocol;
    const origin = window.location.origin;
    const href = window.location.href;
    const ua = typeof navigator !== 'undefined' ? navigator.userAgent : '';
    const win = window as unknown as Record<string, unknown>;

    return Boolean(
        protocol === 'tauri:' ||
        protocol === 'file:' ||
        origin.includes('tauri.localhost') ||
        '__TAURI_INTERNALS__' in window ||
        '__TAURI__' in window ||
        'pywebview' in window ||
        Boolean(win.electronAPI) ||
        href.startsWith('file:') ||
        ua.includes('Electron') ||
        ua.includes('Tauri')
    );
}
