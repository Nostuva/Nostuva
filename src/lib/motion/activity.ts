import { type } from '@tauri-apps/plugin-os';

function usesFocusFallback(): boolean {
	return '__TAURI_OS_PLUGIN_INTERNALS__' in window && type() === 'macos';
}

export function effectPageVisible(): boolean {
	return document.visibilityState !== 'hidden';
}

export function effectPageActive(): boolean {
	return effectPageVisible() && (!usesFocusFallback() || document.hasFocus());
}

export function observeEffectActivity(changed: () => void): () => void {
	const focusFallback = usesFocusFallback();
	document.addEventListener('visibilitychange', changed);
	if (focusFallback) {
		window.addEventListener('blur', changed);
		window.addEventListener('focus', changed);
	}
	return () => {
		document.removeEventListener('visibilitychange', changed);
		if (focusFallback) {
			window.removeEventListener('blur', changed);
			window.removeEventListener('focus', changed);
		}
	};
}
