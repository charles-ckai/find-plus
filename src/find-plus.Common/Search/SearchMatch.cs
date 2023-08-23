using Syncfusion.Drawing;
using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Linq;
using System.Text;
using System.Threading.Tasks;

namespace find_plus.Common.Search
{
	public class SearchMatch
	{
		public string FullPath { get; set; }
		public string BeforeString { get; set; }

		public string MatchString { get; set; }
		public string AfterString { get; set; }
		public int WordIndex { get; set; }
		public int LineNumber { get; set; }

		public int PageNumber { get; set; }

		public bool IsPic { get; set; }

		public Rectangle Rectangle { get; set; }

        public SearchInfo SearchInfo { get; set; }

    }
}
