export type ColourSlot = "colour" | "outline" | "fill";

export function createChromeLayers() {
  let annotating = $state(false);
  let options = $state(false);
  let arrowHead = $state(false);
  let shapeStyle = $state(false);
  let colour = $state<ColourSlot | null>(null);
  let picker = $state(false);

  function reset() {
    annotating = false;
    options = false;
    arrowHead = false;
    shapeStyle = false;
    colour = null;
    picker = false;
  }

  return {
    get annotating() {
      return annotating;
    },
    get options() {
      return options;
    },
    get arrowHead() {
      return arrowHead;
    },
    closeArrowHead() {
      arrowHead = false;
    },
    openArrowHead() {
      arrowHead = true;
    },
    get shapeStyle() {
      return shapeStyle;
    },
    get colour() {
      return colour;
    },
    get picker() {
      return picker;
    },
    enter() {
      annotating = true;
    },
    leave: reset,
    openOptions() {
      options = true;
    },
    openShapeStyle() {
      shapeStyle = true;
    },
    openColour(slot: ColourSlot) {
      colour = slot;
    },
    openPicker() {
      picker = true;
    },
    closePicker() {
      picker = false;
    },
    closeColour() {
      colour = null;
      picker = false;
    },
    back(): boolean {
      if (picker) picker = false;
      else if (colour) colour = null;
      else if (arrowHead) arrowHead = false;
      else if (shapeStyle) shapeStyle = false;
      else if (options) options = false;
      else return false;
      return true;
    },
    clearOptions() {
      options = false;
      arrowHead = false;
      shapeStyle = false;
      colour = null;
      picker = false;
    },
  };
}

export type ChromeLayers = ReturnType<typeof createChromeLayers>;
