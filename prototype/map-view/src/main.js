// PROTOTYPE (throwaway): compares Svelte Flow and Cytoscape.js for the map view.
import { mount } from 'svelte';
import App from './App.svelte';
import './global.css';
mount(App, { target: document.getElementById('app') });
