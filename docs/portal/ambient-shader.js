// Subtle Three.js Custom GLSL Shader Field for Inner Documentation Pages
import * as THREE from './vendor/three.module.min.js';

const canvas = document.getElementById('vux-ambient-stage');
if (canvas) {
  let renderer;
  try {
    renderer = new THREE.WebGLRenderer({ canvas, antialias: true, alpha: true, powerPreference: 'low-power' });
  } catch {
    renderer = null;
  }

  if (renderer) {
    renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 1.5));
    renderer.setSize(window.innerWidth, window.innerHeight);

    const scene = new THREE.Scene();
    const camera = new THREE.OrthographicCamera(-1, 1, 1, -1, 0, 1);

    const easeInOutCubic = (x) => (x < 0.5 ? 4 * x * x * x : 1 - Math.pow(-2 * x + 2, 3) / 2);
    let lightFrom = document.documentElement.getAttribute('data-theme') === 'light' ? 1 : 0;
    let lightTo = lightFrom;
    let lightT = 1;

    window.addEventListener('vux-theme-change', (e) => {
      lightFrom = uniforms.uLight.value;
      lightTo = e.detail && e.detail.theme === 'light' ? 1.0 : 0.0;
      lightT = 0;
    });

    const uniforms = {
      uTime: { value: 0 },
      uRes: { value: new THREE.Vector2(window.innerWidth, window.innerHeight) },
      uLight: { value: lightFrom },
      uScroll: { value: 0 }
    };

    const mat = new THREE.ShaderMaterial({
      uniforms,
      vertexShader: /* glsl */ `
        void main() { gl_Position = vec4(position.xy, 0.0, 1.0); }
      `,
      fragmentShader: /* glsl */ `
        uniform float uTime;
        uniform vec2 uRes;
        uniform float uLight;
        uniform float uScroll;

        void main() {
          vec2 uv = gl_FragCoord.xy / uRes;
          vec2 p = (gl_FragCoord.xy - 0.5 * uRes) / min(uRes.x, uRes.y);
          p.y -= uScroll * 0.25;

          // Subtle analytical SDF contour wave field
          float d1 = length(p - vec2(0.45 * sin(uTime * 0.18), 0.25 * cos(uTime * 0.14))) - 0.36;
          float d2 = length(p + vec2(0.52 * cos(uTime * 0.13), 0.30 * sin(uTime * 0.16))) - 0.28;
          float s = min(d1, d2);
          float iso = smoothstep(0.012, 0.0, abs(fract(s * 8.0 - uTime * 0.08) - 0.5) - 0.465);

          float gx = smoothstep(0.485, 0.5, abs(fract(uv.x * 24.0) - 0.5));
          float gy = smoothstep(0.485, 0.5, abs(fract(uv.y * 14.0 - uScroll * 0.5) - 0.5));
          float grid = max(gx, gy) * 0.16;

          vec3 bgDark = vec3(0.016, 0.027, 0.059);
          vec3 bgLight = vec3(0.933, 0.949, 0.969);
          vec3 bg = mix(bgDark, bgLight, uLight);

          vec3 cCyan = mix(vec3(0.22, 0.74, 0.97), vec3(0.01, 0.52, 0.78), uLight);
          vec3 cEm = mix(vec3(0.20, 0.83, 0.60), vec3(0.02, 0.59, 0.41), uLight);

          vec3 col = bg + cCyan * (iso * 0.18 + grid * 0.35) + cEm * (smoothstep(0.45, 0.0, abs(s)) * 0.06);
          gl_FragColor = vec4(col, 1.0);
        }
      `
    });

    scene.add(new THREE.Mesh(new THREE.PlaneGeometry(2, 2), mat));

    window.addEventListener('resize', () => {
      renderer.setSize(window.innerWidth, window.innerHeight);
      uniforms.uRes.value.set(window.innerWidth, window.innerHeight);
    });

    const reduceMotion = window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)').matches;
    const clock = new THREE.Clock();

    function tick() {
      const dt = Math.min(0.05, clock.getDelta());
      uniforms.uTime.value = reduceMotion ? 1.2 : clock.elapsedTime;
      const maxS = Math.max(1, document.documentElement.scrollHeight - window.innerHeight);
      uniforms.uScroll.value = window.scrollY / maxS;
      if (lightT < 1) {
        lightT = Math.min(1, lightT + dt / 0.6);
        uniforms.uLight.value = lightFrom + (lightTo - lightFrom) * easeInOutCubic(lightT);
      }
      renderer.render(scene, camera);
      if (!reduceMotion || lightT < 1) requestAnimationFrame(tick);
    }
    tick();
  }
}
