export default {
  "name": "15-three-loops",
  "about": "A small chain with three loops and two connections between the same systems.",
  "start": {"homes":[866],"pins":[],"hubs":[],"unfolded":[],"systems":[129,140,154,194,465,477,481,590,636,703,822,855,866,872,925],"unknowns":[{"system":925,"sig_id":"u1"}], "connections": [
    {"id":"c1","a":866,"b":636,"collapsed":false,"imported":false},
    {"id":"c2","a":636,"b":590,"collapsed":false,"imported":false},
    {"id":"c3","a":866,"b":465,"collapsed":false,"imported":false},
    {"id":"c4","a":590,"b":703,"collapsed":false,"imported":false},
    {"id":"c5","a":590,"b":481,"collapsed":false,"imported":false},
    {"id":"c6","a":866,"b":822,"collapsed":false,"imported":false},
    {"id":"c7","a":866,"b":855,"collapsed":false,"imported":false},
    {"id":"c8","a":636,"b":194,"collapsed":false,"imported":false},
    {"id":"c9","a":822,"b":129,"collapsed":false,"imported":false},
    {"id":"c10","a":855,"b":925,"collapsed":false,"imported":false},
    {"id":"c11","a":481,"b":477,"collapsed":false,"imported":false},
    {"id":"c12","a":866,"b":872,"collapsed":false,"imported":false},
    {"id":"c13","a":855,"b":140,"collapsed":true,"imported":false},
    {"id":"c14","a":866,"b":154,"collapsed":false,"imported":false},
    {"id":"c15","a":465,"b":822,"collapsed":false,"imported":false},
    {"id":"c16","a":140,"b":481,"collapsed":false,"imported":false},
    {"id":"c17","a":465,"b":636,"collapsed":false,"imported":false},
    {"id":"c18","a":866,"b":872,"collapsed":false,"imported":false}
  ]},
  "steps": [
    {"name":"A system is added","follow":866,"changes":[{"do":"add","from":703,"system":238,"connection":"c19"}]},
    {"name":"An unknown system becomes known, with two new unknown systems past it","follow":866,"changes":[{"do":"add","from":925,"system":917,"connection":"c20","unknown":"u1"},{"do":"scan","system":917,"sig_ids":["u2","u3"]}]},
    {"name":"A short loop is closed","follow":866,"changes":[{"do":"connect","a":129,"b":855,"connection":"c21"}]},
    {"name":"A long loop is closed","follow":866,"changes":[{"do":"connect","a":238,"b":822,"connection":"c22"}]},
    {"name":"Two systems get a second connection","follow":866,"changes":[{"do":"connect","a":925,"b":917,"connection":"c23"}]},
    {"name":"A connection collapses","follow":866,"changes":[{"do":"collapse","connection":"c10"}]},
    {"name":"A chain is cut off","follow":866,"changes":[{"do":"cut","connection":"c10"}]},
    {"name":"The cut is undone","follow":866,"changes":[{"do":"undo"}],"sameAs":2},
    {"name":"Several changes at once after a sync","follow":866,"changes":[{"do":"add","from":129,"system":208,"connection":"c25"},{"do":"add","from":866,"system":773,"connection":"c24"},{"do":"add","from":773,"system":608,"connection":"c26"},{"do":"connect","a":129,"b":465,"connection":"c27"},{"do":"scan","system":140,"sig_ids":["u4"]},{"do":"collapse","connection":"c20"},{"do":"cut","connection":"c8"}]}
  ]
};
