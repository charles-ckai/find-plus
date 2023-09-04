using System;
using System.Collections.Generic;
using System.Linq;
using System.Text;
using System.Threading.Tasks;

namespace find_plus.Common.Search
{
	public class SearchDocMatch: SearchMatchBase
	{

        public string StartTextPositionStr { get; set; }
		public string EndTextPositionStr { get; set; }


		public int IndexInSearch { get; set; }

	}
}
