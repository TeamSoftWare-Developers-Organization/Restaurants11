/**
 * التحقق مما إذا كان التطبيق يعمل داخل بيئة سطح مكتب محلية (غير المتصفح العادي).
 */
export function isDesktopRuntime(): boolean {
    if (typeof window === 'undefined') {
        return false;
    }

    const protocol = window.location.protocol;
    const href = window.location.href;
    const ua = typeof navigator !== 'undefined' ? navigator.userAgent : '';
    const win = window as unknown as Record<string, unknown>;

    return Boolean(
        protocol === 'file:' ||
        'pywebview' in window ||
        Boolean(win.electronAPI) ||
        href.startsWith('file:') ||
        ua.includes('Electron')
    );
}
