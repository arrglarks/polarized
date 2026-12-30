export default {
  "name": "15-one-loop",
  "about": "A small chain with one loop.",
  "start": {"homes":[298],"pins":[],"hubs":[],"unfolded":[],"systems":[110,136,152,208,298,440,508,603,718,759,831,838,870,892,929],"unknowns":[{"system":929,"sig_id":"u1"},{"system":110,"sig_id":"u2"}], "connections": [
    {"id":"c1","a":298,"b":440,"collapsed":false,"imported":false},
    {"id":"c2","a":298,"b":831,"collapsed":false,"imported":false},
    {"id":"c3","a":298,"b":110,"collapsed":false,"imported":false},
    {"id":"c4","a":831,"b":136,"collapsed":false,"imported":false},
    {"id":"c5","a":298,"b":718,"collapsed":false,"imported":false},
    {"id":"c6","a":298,"b":759,"collapsed":false,"imported":false},
    {"id":"c7","a":759,"b":929,"collapsed":false,"imported":false},
    {"id":"c8","a":929,"b":870,"collapsed":false,"imported":false},
    {"id":"c9","a":929,"b":208,"collapsed":false,"imported":false},
    {"id":"c10","a":759,"b":892,"collapsed":false,"imported":false},
    {"id":"c11","a":892,"b":838,"collapsed":false,"imported":false},
    {"id":"c12","a":298,"b":152,"collapsed":false,"imported":false},
    {"id":"c13","a":208,"b":508,"collapsed":false,"imported":false},
    {"id":"c14","a":298,"b":603,"collapsed":false,"imported":false},
    {"id":"c15","a":831,"b":929,"collapsed":false,"imported":false}
  ]},
  "steps": [
    {"name":"A system is added","follow":298,"changes":[{"do":"add","from":136,"system":845,"connection":"c16"}]},
    {"name":"An unknown system becomes known, with two new unknown systems past it","follow":298,"changes":[{"do":"add","from":110,"system":214,"connection":"c17","unknown":"u2"},{"do":"scan","system":214,"sig_ids":["u3","u4"]}]},
    {"name":"A short loop is closed","follow":298,"changes":[{"do":"connect","a":718,"b":929,"connection":"c18"}]},
    {"name":"A long loop is closed","follow":298,"changes":[{"do":"connect","a":508,"b":845,"connection":"c19"}]},
    {"name":"Two systems get a second connection","follow":298,"changes":[{"do":"connect","a":298,"b":110,"connection":"c20"}]},
    {"name":"A connection collapses","follow":298,"changes":[{"do":"collapse","connection":"c1"}]},
    {"name":"A chain is cut off","follow":298,"changes":[{"do":"cut","connection":"c10"}]},
    {"name":"The cut is undone","follow":298,"changes":[{"do":"undo"}],"sameAs":2},
    {"name":"Several changes at once after a sync","follow":298,"changes":[{"do":"add","from":759,"system":104,"connection":"c22"},{"do":"add","from":892,"system":560,"connection":"c21"},{"do":"add","from":560,"system":494,"connection":"c23"},{"do":"connect","a":759,"b":845,"connection":"c24"},{"do":"scan","system":298,"sig_ids":["u5"]},{"do":"collapse","connection":"c14"},{"do":"cut","connection":"c17"}]}
  ]
};
