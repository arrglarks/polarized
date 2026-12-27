// Whether the Destinations box is open. Kept apart from the map's component,
// which is made anew for each map: a box left open or closed stays so on the
// next one.

class DestinationsState {
  open = $state(true);

  toggle(): void {
    this.open = !this.open;
  }
}

export const destinationsState = new DestinationsState();
