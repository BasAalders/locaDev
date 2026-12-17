import { sveltekit } from '@sveltejs/kit/vite';
import tailwindcss from '@tailwindcss/vite';
import { defineConfig } from 'vitest/config';

export default defineConfig({
	plugins: [tailwindcss(), sveltekit()],
	// `tauri dev` expects a fixed port and must see Rust's errors.
	clearScreen: false,
	server: { port: 1420, strictPort: true },
	test: {
		include: ['tests/unit/**/*.test.ts'],
		alias: { '$lib': new URL('./src/lib', import.meta.url).pathname },
		environment: 'node'
	}
});
