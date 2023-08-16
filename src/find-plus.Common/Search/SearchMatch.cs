using System;
using System.Collections.Generic;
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

        public long LineNumber { get; set; }

		public long PageNumber { get; set; }

	}
}
