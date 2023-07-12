using ReactiveUI;
using System;
using System.Collections.Generic;
using System.Linq;
using System.Reactive;
using System.Text;
using System.Threading.Tasks;

namespace find_plus.Models.Navigates
{
	public class NavigateIconInfo:ReactiveObject
	{
        public int index { get; set; }

		public string Tip { get; set; }

		public string Icon { get; set; }
    }
}
