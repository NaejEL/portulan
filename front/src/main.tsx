import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import { MantineProvider } from '@mantine/core';
import '@mantine/core/styles.css';
import '@mantine/charts/styles.css';
import '@xyflow/react/dist/style.css';
import 'react-grid-layout/css/styles.css';
import './styles.css';
import { theme, resolver } from './app/theme';
import { paletteCss, storedPalette } from './app/palettes';
import { App } from './App';

// Palette tokens for the 12 combinations, applied before the first paint.
const style = document.createElement('style');
style.textContent = paletteCss();
document.head.appendChild(style);
document.documentElement.dataset.palette = storedPalette();

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <MantineProvider theme={theme} cssVariablesResolver={resolver} defaultColorScheme="auto">
      <App />
    </MantineProvider>
  </StrictMode>,
);
