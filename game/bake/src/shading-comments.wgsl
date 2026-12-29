// /*
/* outer /* nested */
alias shading = f32;
*/
/* closed */ /* // the outer block is still open
alias shading = f32;
*/
/* before */ alias shading = f32; // used
@vertex fn v() -> @builtin(position) vec4f { return vec4f(f32(shading(0.5))); }
