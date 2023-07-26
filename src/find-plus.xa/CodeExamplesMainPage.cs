using find_plus.xa.CodeExamples;
using System;
using Xamarin.Forms;

namespace find_plus.xa
{
    public class CodeExamplesMainPage : ContentPage
    {
        public CodeExamplesMainPage()
        {
            // Define command for the items in the TableView.
            Command<Type> navigateCommand =
                new Command<Type>(async (pageType) =>
                {
                    Page page = (Page)Activator.CreateInstance(pageType);
                    await Navigation.PushAsync(page);
                });

            Content = new TableView
            {
                Intent = TableIntent.Menu,
                Root = new TableRoot
                {
                    new TableSection("Views for Presentation")
                    {
                        new TextCell
                        {
                            Text = "Label",
                            Detail = "Display a text string",
                            Command = navigateCommand,
                            CommandParameter = typeof(LabelDemoPage)
                        },

                        new TextCell
                        {
                            Text = "Image",
                            Detail = "Display a bitmap",
                            Command = navigateCommand,
                            CommandParameter = typeof(ImageDemoPage)
                        },

                        new TextCell
                        {
                            Text = "BoxView",
                            Detail = "Display a colored rectangle",
                            Command = navigateCommand,
                            CommandParameter = typeof(BoxViewDemoPage)
                        },

                        new TextCell
                        {
                            Text = "WebView",
                            Detail = "Display a Web page",
                            Command = navigateCommand,
                            CommandParameter = typeof(WebViewDemoPage)
                        },

                        new TextCell
                        {
                            Text = "OpenGLView",
                            Detail = "Display OpenGL Graphics",
                            Command = navigateCommand,
                            CommandParameter = typeof(OpenGLViewDemoPage)
                        },

                        new TextCell
                        {
                            Text = "Map",
                            Detail = "Display a map",
                            Command = navigateCommand,
                            CommandParameter = typeof(MapDemoPage)
                        }
                    },

                    new TableSection("Views that Initiate Commands")
                    {
                        new TextCell
                        {
                            Text = "Button",
                            Detail = "Initiate a command",
                            Command = navigateCommand,
                            CommandParameter = typeof(ButtonDemoPage)
                        },

                        new TextCell
                        {
                            Text = "ImageButton",
                            Detail = "Initiate a command",
                            Command = navigateCommand,
                            CommandParameter = typeof(ImageButtonDemoPage)
                        },

                        new TextCell
                        {
                            Text = "RefreshView",
                            Detail = "Initiate a command",
                            Command = navigateCommand,
                            CommandParameter = typeof(RefreshViewDemoPage)
                        },

                        new TextCell
                        {
                            Text = "SearchBar",
                            Detail = "Initiate a search",
                            Command = navigateCommand,
                            CommandParameter = typeof(SearchBarDemoPage)
                        },

                        new TextCell
                        {
                            Text = "SwipeView",
                            Detail = "Initiate a command",
                            Command = navigateCommand,
                            CommandParameter = typeof(SwipeViewDemoPage)
                        }
                    },

                    new TableSection("Views for Common Data Types")
                    {
                        new TextCell
                        {
                            Text = "CheckBox (bool)",
                            Detail = "Select a Boolean value",
                            Command = navigateCommand,
                            CommandParameter = typeof(CheckBoxPage)
                        },

                        new TextCell
                        {
                            Text = "Slider (double)",
                            Detail = "Select a number from a continuous range",
                            Command = navigateCommand,
                            CommandParameter = typeof(SliderDemoPage)
                        },

                        new TextCell
                        {
                            Text = "Stepper (double)",
                            Detail = "Select a number from discrete increments",
                            Command = navigateCommand,
                            CommandParameter = typeof(StepperDemoPage)
                        },

                        new TextCell
                        {
                            Text = "Switch (bool)",
                            Detail = "Select a Boolean value",
                            Command = navigateCommand,
                            CommandParameter = typeof(SwitchDemoPage)
                        },

                        new TextCell
                        {
                            Text = "DatePicker",
                            Detail = "Select a date",
                            Command = navigateCommand,
                            CommandParameter = typeof(DatePickerDemoPage)
                        },

                        new TextCell
                        {
                            Text = "TimePicker",
                            Detail = "Select a time",
                            Command = navigateCommand,
                            CommandParameter = typeof(TimePickerDemoPage)
                        }
                    },

                    new TableSection("Views for Editing Text")
                    {
                        new TextCell
                        {
                            Text = "Entry (single line)",
                            Detail = "Edit a single line of text",
                            Command = navigateCommand,
                            CommandParameter = typeof(EntryDemoPage)
                        },

                        new TextCell
                        {
                            Text = "Editor (multiple lines)",
                            Detail = "Edit a body of text",
                            Command = navigateCommand,
                            CommandParameter = typeof(EditorDemoPage)
                        }
                    },

                    new TableSection("Views to Indicate Activity")
                    {
                        new TextCell
                        {
                            Text = "ActivityIndicator",
                            Detail = "Show that the program is busy",
                            Command = navigateCommand,
                            CommandParameter = typeof(ActivityIndicatorDemoPage)
                        },

                        new TextCell
                        {
                            Text = "ProgressBar",
                            Detail = "Show the progress of a program task",
                            Command = navigateCommand,
                            CommandParameter = typeof(ProgressBarDemoPage)
                        }
                    },

                    new TableSection("Views that Display Collections")
                    {
                        new TextCell
                        {
                            Text = "CarouselView",
                            Detail = "Present data in a carousel layout",
                            Command = navigateCommand,
                            CommandParameter = typeof(CarouselViewDemoPage)
                        },

                        new TextCell
                        {
                            Text = "CollectionView",
                            Detail = "Select from a list of data items",
                            Command = navigateCommand,
                            CommandParameter = typeof(CollectionViewDemoPage)
                        },

                        new TextCell
                        {
                            Text = "ListView",
                            Detail = "Select from a list of data items",
                            Command = navigateCommand,
                            CommandParameter = typeof(ListViewDemoPage)
                        },

                        new TextCell
                        {
                            Text = "IndicatorView",
                            Detail = "Display indicators for each item in a CarouselView",
                            Command = navigateCommand,
                            CommandParameter = typeof(IndicatorViewDemoPage)
                        },

                        new TextCell
                        {
                            Text = "Picker",
                            Detail = "Select from a list of text items",
                            Command = navigateCommand,
                            CommandParameter = typeof(PickerDemoPage)
                        },

                        new TextCell
                        {
                            Text = "TableView for a menu",
                            Detail = "Show a table suitable for a menu",
                            Command = navigateCommand,
                            CommandParameter = typeof(TableViewMenuDemoPage)
                        },

                        new TextCell
                        {
                            Text = "TableView for a form",
                            Detail = "Show a table suitable for a form",
                            Command = navigateCommand,
                            CommandParameter = typeof(TableViewFormDemoPage)
                        }
                    },

                    new TableSection("Cells")
                    {
                        new TextCell
                        {
                            Text = "TextCell",
                            Detail="Display text in a ListView or TableView",
                            Command = navigateCommand,
                            CommandParameter = typeof(TextCellDemoPage)
                        },

                        new TextCell
                        {
                            Text = "ImageCell",
                            Detail="Display a bitmap in a ListView or TableView",
                            Command = navigateCommand,
                            CommandParameter = typeof(ImageCellDemoPage)
                        },

                        new TextCell
                        {
                            Text = "SwitchCell",
                            Detail="Display a Switch in a ListView or TableView",
                            Command = navigateCommand,
                            CommandParameter = typeof(SwitchCellDemoPage)
                        },

                        new TextCell
                        {
                            Text = "EntryCell",
                            Detail="Display an Entry in a ListView or TableView",
                            Command = navigateCommand,
                            CommandParameter = typeof(EntryCellDemoPage)
                        }
                    },

                    new TableSection("Layouts with Single Content")
                    {
                        new TextCell
                        {
                            Text = "ContentView",
                            Detail = "Host a single child",
                            Command = navigateCommand,
                            CommandParameter = typeof(ContentViewDemoPage)
                        },
                        new TextCell
                        {
                            Text = "Frame",
                            Detail = "Show a rectangle around a single child",
                            Command = navigateCommand,
                            CommandParameter = typeof(FrameDemoPage)
                        },
                        new TextCell
                        {
                            Text = "ScrollView",
                            Detail = "Scroll an item too large for the page",
                            Command = navigateCommand,
                            CommandParameter = typeof(ScrollViewDemoPage)
                        }
                    },

                    new TableSection("Layouts with Multiple Children")
                    {
                        new TextCell
                        {
                            Text = "StackLayout",
                            Detail = "Arrange children in a stack",
                            Command = navigateCommand,
                            CommandParameter = typeof(StackLayoutDemoPage)
                        },
                        new TextCell
                        {
                            Text = "AbsoluteLayout",
                            Detail = "Arrange children by coordinate positions",
                            Command = navigateCommand,
                            CommandParameter = typeof(AbsoluteLayoutDemoPage)
                        },
                        new TextCell
                        {
                            Text = "Grid",
                            Detail = "Arrange children in a grid",
                            Command = navigateCommand,
                            CommandParameter = typeof(GridDemoPage)
                        },
                        new TextCell
                        {
                            Text = "RelativeLayout",
                            Detail = "Arrange children relative to each other",
                            Command = navigateCommand,
                            CommandParameter = typeof(RelativeLayoutDemoPage)
                        },
                        new TextCell
                        {
                            Text = "FlexLayout",
                            Detail = "Arrange children in a stack or a wrapped stack",
                            Command = navigateCommand,
                            CommandParameter = typeof(FlexLayoutDemoPage)
                        }
                    },

                    new TableSection("Pages")
                    {
                        new TextCell
                        {
                            Text = "ContentPage",
                            Detail = "Present a normal page",
                            Command = navigateCommand,
                            CommandParameter = typeof(ContentPageDemoPage)
                        },
                        new TextCell
                        {
                            Text = "NavigationPage",
                            Detail = "Present a navigatable page",
                            Command = navigateCommand,
                            CommandParameter = typeof(NavigationPageDemoPage)
                        },
                        new TextCell
                        {
                            Text = "MasterDetailPage",
                            Detail = "Present two pages with a list and an item",
                            Command = navigateCommand,
                            CommandParameter = typeof(MasterDetailPageDemoPage)
                        },
                        new TextCell
                        {
                            Text = "TabbedPage",
                            Detail = "Present a page with tabs",
                            Command = navigateCommand,
                            CommandParameter = typeof(TabbedPageDemoPage)
                        },
                        new TextCell
                        {
                            Text = "CarouselPage",
                            Detail = "Present a horizontally scrollable page",
                            Command = navigateCommand,
                            CommandParameter = typeof(CarouselPageDemoPage)
                        }
                    }
                }
            };
        }
    }
}
